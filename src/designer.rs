//! Turns a described rod into a profile, with a chatbot that runs on this PC
//! through Ollama. It can only fill in a form: everything is checked here, and
//! nothing is used until the person presses the button.
use crate::pack::Pack;
use crate::profile::{Act, BarMode, Extra, Profile, Region, Rgb};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{io::{Read, Write}, net::TcpStream, process::{Child, Command}, time::{Duration, Instant}};

const ADDRESS: &str = "127.0.0.1:11434";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub role: String,
    pub content: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub name: String,
    /// The built-in rod it plays most like.
    pub like: String,
    pub bar_colors: Vec<Vec<i64>>,
    pub fish_color: Vec<i64>,
    pub features: Vec<Feature>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feature {
    pub what: String,
    #[serde(rename = "where")]
    pub place: String,
    pub color: Vec<i64>,
    #[serde(rename = "do")]
    pub act: String,
    pub key: String,
}

pub const PLACES: [(&str, Region); 5] = [
    ("on_bar", [0.29, 0.83, 0.71, 0.885]),
    ("above_bar", [0.29, 0.60, 0.71, 0.825]),
    ("below_bar", [0.29, 0.89, 0.71, 0.97]),
    ("middle_of_screen", [0.30, 0.25, 0.70, 0.60]),
    ("anywhere", [0.05, 0.08, 0.95, 0.82]),
];

fn rgb(v: &[i64]) -> Option<Rgb> {
    let c: Vec<u8> = v.iter().map(|&n| n.clamp(0, 255) as u8).collect();
    c.try_into().ok()
}

/// A single letter or digit, or one of the named keys.
pub fn key_name(s: &str) -> Option<String> {
    let s = s.trim().to_uppercase();
    let known = ["SHIFT", "CTRL", "ALT", "SPACE"].contains(&s.as_str());
    (known || s.len() == 1 && s.chars().all(|c| c.is_ascii_alphanumeric())).then_some(s)
}

impl Draft {
    /// The rod, and what had to be left out because it made no sense.
    pub fn build(&self, builtin: &[Profile], base: Option<&Profile>) -> (Profile, Vec<String>) {
        let mut left_out = vec![];
        let like = builtin.iter().find(|p| p.name.eq_ignore_ascii_case(self.like.trim()));
        let plain = builtin.iter().find(|p| p.name == "Basic white bar");
        let mut p = base.or(like).or(plain).cloned().unwrap_or_default();
        let name: String = self.name.chars().filter(|c| !c.is_control()).take(40).collect();
        if !name.trim().is_empty() {
            p.name = name.trim().into();
        }
        if builtin.iter().any(|b| b.name == p.name) {
            p.name = format!("My {}", p.name);
        }
        let bar: Vec<Rgb> = self.bar_colors.iter().filter_map(|c| rgb(c)).take(12).collect();
        // A described color is only roughly right, and a rod with its own way of
        // finding the bar knows better.
        if !bar.is_empty() && p.bar_mode == BarMode::Fill && p.bar_colors == [[255; 3]] && bar != [[255; 3]] {
            p.accent = bar[0];
            (p.bar_colors, p.bar_tolerance) = (bar, 30);
        }
        if let Some(c) = rgb(&self.fish_color).filter(|_| p.fish_colors == Profile::default().fish_colors && p.bar_colors != [[255; 3]]) {
            (p.fish_colors, p.fish_tolerance) = (vec![c], 24);
        }
        for f in self.features.iter().take(6) {
            let act = match f.act.as_str() {
                "click_it" => Some(Act::Click),
                "move_bar_to_it" => Some(Act::BarTo),
                "press_key" => key_name(&f.key).map(Act::Press),
                _ => None,
            };
            let place = PLACES.iter().find(|q| q.0 == f.place);
            match (act, place, rgb(&f.color)) {
                (Some(act), Some(place), Some(color)) => p.extras.push(Extra {
                    name: f.what.chars().take(60).collect(), watch: place.1, colors: vec![color], act,
                    // "Yellow" is only roughly the real color.
                    tolerance: 45, ..Extra::default()
                }),
                _ => left_out.push(f.what.clone()),
            }
        }
        (p, left_out)
    }
}

/// What a rod's extras do, in words.
pub fn explain(e: &Extra) -> String {
    let place = PLACES.iter().find(|q| q.1 == e.watch).map_or("in its area", |q| match q.0 {
        "on_bar" => "on the bar",
        "above_bar" => "above the bar",
        "below_bar" => "below the bar",
        "middle_of_screen" => "in the middle of the screen",
        _ => "anywhere on screen",
    });
    let act = match &e.act {
        Act::Click => "click it".into(),
        Act::BarTo => "move the bar to it".into(),
        Act::Press(k) => format!("press {k}"),
    };
    format!("When its color shows {place}, {act}")
}

/// A plain request to this PC only. HTTP 1.0 keeps the answer in one piece.
fn http(address: &str, method: &str, path: &str, body: &str, patience: Duration) -> Result<Value, String> {
    let target = address.parse().map_err(|_| "bad address")?;
    let mut s = TcpStream::connect_timeout(&target, Duration::from_secs(2)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(patience)).map_err(|e| e.to_string())?;
    write!(s, "{method} {path} HTTP/1.0\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).map_err(|e| e.to_string())?;
    let mut all = vec![];
    s.take(8 << 20).read_to_end(&mut all).map_err(|e| e.to_string())?;
    let all = String::from_utf8_lossy(&all);
    let (head, body) = all.split_once("\r\n\r\n").ok_or("no answer")?;
    let v: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    if head.split_whitespace().nth(1) != Some("200") {
        return Err(v["error"].as_str().unwrap_or("the chatbot refused").into());
    }
    Ok(v)
}

/// Keeps Ollama running while the chat is used. Stops it again only if it was started here.
pub struct Bot {
    address: String,
    started: Option<Child>,
    /// The chatbot that came with Starlight, rather than Ollama.
    packed: bool,
    pub model: String,
}

/// Starts a program without a console window.
fn launch(c: &mut Command) -> std::io::Result<Child> {
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(c, 0x0800_0000);
    let child = c.spawn()?;
    crate::win::end_with_us(&child);
    Ok(child)
}

impl Bot {
    /// The chatbot in `dir`: llama.cpp's server and a model. It only answers this PC.
    pub fn packed(dir: &std::path::Path) -> Result<Self, String> {
        let free = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?;
        // Half the processor, so the game keeps running well.
        let threads = (std::thread::available_parallelism().map_or(4, usize::from) / 2).clamp(2, 8).to_string();
        let port = free.port().to_string();
        let mut c = Command::new(dir.join("llama-server.exe"));
        c.current_dir(dir).args(["-m", "model.gguf", "--host", "127.0.0.1", "--port", &port, "-c", "6144", "-np", "1", "--threads", &threads]);
        let child = launch(&mut c).map_err(|e| format!("The chatbot didn't start: {e}"))?;
        let mut bot = Bot { address: format!("127.0.0.1:{port}"), started: Some(child), packed: true, model: "Starlight's chatbot".into() };
        let began = Instant::now();
        loop {
            if http(&bot.address, "GET", "/health", "", Duration::from_secs(3)).is_ok() {
                return Ok(bot);
            }
            let gone = bot.started.as_mut().is_some_and(|c| !matches!(c.try_wait(), Ok(None)));
            if gone || began.elapsed() > Duration::from_secs(60) {
                return Err("The chatbot didn't start.".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// The chatbot inside this exe, or else Ollama's.
    pub fn open(progress: impl FnMut(f32)) -> Result<Self, String> {
        let Some(p) = std::env::current_exe().ok().and_then(|e| Pack::of(&e)) else { return Self::ollama() };
        let dir = p.folder();
        p.unpack(&dir, progress).map_err(|e| format!("Couldn't unpack the chatbot: {e}"))?;
        Self::packed(&dir)
    }

    fn ollama() -> Result<Self, String> {
        let mut bot = Bot { address: ADDRESS.into(), started: None, packed: false, model: String::new() };
        let tags = |patience| http(ADDRESS, "GET", "/api/tags", "", Duration::from_secs(patience));
        let mut list = tags(3);
        if list.is_err() {
            let local = std::env::var("LOCALAPPDATA").map(|p| format!("{p}\\Programs\\Ollama\\ollama.exe")).unwrap_or_default();
            let exe = if std::path::Path::new(&local).exists() { local } else { "ollama".into() };
            let mut c = Command::new(exe);
            c.arg("serve");
            bot.started = Some(launch(&mut c).map_err(|_| "The chat needs Ollama, which isn't installed. Get it from ollama.com.".to_string())?);
            let began = Instant::now();
            while list.is_err() && began.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(300));
                list = tags(3);
            }
        }
        let list = list.map_err(|e| format!("Ollama didn't start: {e}"))?;
        let mut models: Vec<(u64, String)> = list["models"].as_array().into_iter().flatten()
            .filter(|m| !m["name"].as_str().unwrap_or("").contains("embed"))
            .filter_map(|m| Some((m["size"].as_u64()?, m["name"].as_str()?.to_string()))).collect();
        models.sort();
        // The biggest that still leaves room for Roblox, or the smallest there is.
        let pick = models.iter().rev().find(|m| (1..6_000_000_000).contains(&m.0)).or(models.first());
        bot.model = pick.map(|m| m.1.clone()).ok_or("Ollama has no chat model yet. Run: ollama pull qwen3.5:4b")?;
        Ok(bot)
    }

    /// Picks the facts out of one message.
    pub fn find(&self, question: &str, text: &str) -> Result<crate::talk::Facts, String> {
        let s = json!({"type": "string"});
        let schema = json!({"type": "object", "required": ["name", "bar_color", "things"], "properties": {"name": s, "bar_color": s,
            "things": {"type": "array", "maxItems": 4, "items": {"type": "object", "required": ["what", "color", "where", "key"],
                "properties": {"what": s, "color": s, "where": s, "key": s}}}}});
        let rules = "Copy facts out of a player's message about a fishing rod. Use only the player's exact words. Use \"\" for anything the message doesn't say.
name: the rod's name. bar_color: the color of the bar. things: each thing that shows up on screen, with what (2 to 4 words), color, where, and key (the key to press).";
        let shot = |q: &str, a: Value| [json!({"role": "user", "content": q}), json!({"role": "assistant", "content": a.to_string()})];
        let mut messages = vec![json!({"role": "system", "content": rules})];
        messages.extend(shot("Question: What's the rod called, and what's special about it?\nMessage: Ember Pike, bar is red and a green leaf floats under the bar so i press F",
            json!({"name": "Ember Pike", "bar_color": "red", "things": [{"what": "green leaf", "color": "green", "where": "under the bar", "key": "F"}]})));
        messages.extend(shot("Question: What's the rod called, and what's special about it?\nMessage: the Mossy Stick it just has a brown bar",
            json!({"name": "Mossy Stick", "bar_color": "brown", "things": []})));
        messages.push(json!({"role": "user", "content": format!("Question: {question}\nMessage: {text}")}));
        let v = if self.packed {
            let body = json!({"messages": messages, "temperature": 0, "max_tokens": 250, "cache_prompt": true, "chat_template_kwargs": {"enable_thinking": false},
                "response_format": {"type": "json_schema", "json_schema": {"name": "facts", "schema": schema}}});
            http(&self.address, "POST", "/v1/chat/completions", &body.to_string(), Duration::from_secs(60))?["choices"][0].take()
        } else {
            let body = json!({"model": self.model, "messages": messages, "stream": false, "think": false, "format": schema,
                "keep_alive": "5m", "options": {"temperature": 0, "num_ctx": 4096, "num_predict": 250}});
            http(&self.address, "POST", "/api/chat", &body.to_string(), Duration::from_secs(60))?
        };
        let text = v["message"]["content"].as_str().ok_or("the chatbot sent nothing")?;
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

}

impl Drop for Bot {
    fn drop(&mut self) {
        if let Some(mut c) = self.started.take() {
            if !self.packed {
                // Frees the graphics card first; its helper would outlive it otherwise.
                let body = json!({"model": self.model, "keep_alive": 0}).to_string();
                let _ = http(&self.address, "POST", "/api/generate", &body, Duration::from_secs(5));
            }
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
