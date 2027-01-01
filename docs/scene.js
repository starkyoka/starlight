// The default Roblox R6 rig fishing off a dock at dusk, seen from the side. rig.js holds its meshes. Plain WebGL 2, no libraries.
(() => {
const cv = document.getElementById('sky'), gl = cv.getContext('webgl2', {antialias: true, alpha: false, powerPreference: 'low-power'});
if (!gl) return; // the CSS dusk gradient behind the canvas stays
const still = matchMedia('(prefers-reduced-motion:reduce)').matches;
const {sin, cos, PI, hypot, max, min, sqrt, abs, floor, exp} = Math, TAU = PI * 2;
const sub = (a, b) => a.map((v, i) => v - b[i]), add = (a, b) => a.map((v, i) => v + b[i]), mul = (a, s) => a.map(v => v * s), mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], norm = a => mul(a, 1 / (hypot(...a) || 1));
const ease = (t, a, b) => { t = max(0, min(1, (t - a) / (b - a))); return t * t * (3 - 2 * t); };
// column-major 4x4
const M = (a, b) => { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3]; return o; };
const at = (x, y, z) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1], size = (x, y = x, z = x) => [x, 0, 0, 0, 0, y, 0, 0, 0, 0, z, 0, 0, 0, 0, 1];
const rx = a => [1, 0, 0, 0, 0, cos(a), sin(a), 0, 0, -sin(a), cos(a), 0, 0, 0, 0, 1], ry = a => [cos(a), 0, -sin(a), 0, 0, 1, 0, 0, sin(a), 0, cos(a), 0, 0, 0, 0, 1], rz = a => [cos(a), sin(a), 0, 0, -sin(a), cos(a), 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
const all = (...m) => m.reduce(M);
const look = (e, c) => { const z = norm(sub(e, c)), x = norm(cross([0, 1, 0], z)), y = cross(z, x); return [x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, e), -dot(y, e), -dot(z, e), 1]; };
// stands a unit-high shape between two points
const span = (a, b, w, d = w) => { const v = sub(b, a), l = hypot(...v), y = mul(v, 1 / l); let x = norm(cross(y, [0, 0, 1])); if (hypot(...cross(y, [0, 0, 1])) < .01) x = [1, 0, 0]; const z = cross(x, y), m = mul(add(a, b), .5); return [...mul(x, w), 0, ...mul(y, l), 0, ...mul(z, d), 0, ...m, 1]; };

// --- shapes
const shape = (v, ix) => { const a = gl.createVertexArray(); gl.bindVertexArray(a); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(v), gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 24, 12); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(ix), gl.STATIC_DRAW); return {a, n: ix.length}; };
const grid = (v, ix, w, h, f) => { const b = v.length / 6; for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) v.push(...f(i, j)); for (let j = 0; j < h - 1; j++) for (let i = 0; i < w - 1; i++) { const q = b + j * w + i; ix.push(q, q + 1, q + w, q + 1, q + w + 1, q + w); } };
const boxes = {}, box = (x, y, z, r = .1) => boxes[[x, y, z, r]] ||= (() => {
  const h = [x / 2, y / 2, z / 2], k = 4, v = [], ix = [], line = n => { const o = []; for (let i = 0; i <= k; i++) o.push(-h[n] + r * i / k); for (let i = k; i >= 0; i--) o.push(h[n] - r * i / k); return o; };
  for (let n = 0; n < 3; n++) for (const s of [-1, 1]) { const a = (n + 1) % 3, b = (n + 2) % 3, A = line(a), B = line(b);
    grid(v, ix, A.length, B.length, (i, j) => { const p = [0, 0, 0]; p[n] = s * h[n]; p[a] = A[i]; p[b] = B[j]; const q = p.map((c, e) => max(-h[e] + r, min(h[e] - r, c))), d = norm(sub(p, q)); return [...add(q, mul(d, r)), ...d]; }); }
  return shape(v, ix); })();
// spins an outline of [radius, height] points
const lathe = (pts, n = 28) => { const v = [], ix = []; for (let s = 0; s < pts.length - 1; s++) { const [a, b] = [pts[s], pts[s + 1]], nr = b[1] - a[1], ny = a[0] - b[0], l = hypot(nr, ny) || 1;
  grid(v, ix, n + 1, 2, (i, j) => { const t = i / n * TAU, p = j ? b : a; return [cos(t) * p[0], p[1], sin(t) * p[0], cos(t) * nr / l, ny / l, sin(t) * nr / l]; }); } return shape(v, ix); };
const ball = (() => { const v = [], ix = []; grid(v, ix, 25, 17, (i, j) => { const a = i / 24 * TAU, b = j / 16 * PI, p = [cos(a) * sin(b), cos(b), sin(a) * sin(b)]; return [...p, ...p]; }); return shape(v, ix); })();
const stick = lathe([[0, -.5], [1, -.5], [1, .5], [0, .5]], 14);
// --- the R6 rig: Roblox's meshes, and its Motor6D joints as [parent, C0, C1]
const bytes = b => Uint8Array.from(atob(b), c => c.charCodeAt(0)).buffer, part = n => { const q = new Int16Array(bytes(RIG[n][0])), v = [], uv = []; for (let i = 0; i < q.length; i += 8) { for (let k = 0; k < 6; k++) v.push(q[i + k] / 8192); uv.push(q[i + 6] / 8192, q[i + 7] / 8192); } const s = shape(v, [...new Uint16Array(bytes(RIG[n][1]))]); gl.bindVertexArray(s.a); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(uv), gl.STATIC_DRAW); gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 2, gl.FLOAT, false, 0, 0); return s; };
const PARTS = Object.fromEntries(['head', 'torso', 'larm', 'rarm', 'lleg', 'rleg'].map(n => [n, part(n)]));
const cf = (x, y, z, ...m) => [m[0], m[3], m[6], 0, m[1], m[4], m[7], 0, m[2], m[5], m[8], 0, x, y, z, 1], flip = m => { const o = [m[0], m[4], m[8], 0, m[1], m[5], m[9], 0, m[2], m[6], m[10], 0]; return [...o, ...[0, 1, 2].map(i => -(o[i] * m[12] + o[4 + i] * m[13] + o[8 + i] * m[14])), 1]; };
const RT = [0, 0, 1, 0, 1, 0, -1, 0, 0], LT = [0, 0, -1, 0, 1, 0, 1, 0, 0], NK = [-1, 0, 0, 0, 0, 1, 0, 1, 0];
const JOINTS = {head: [cf(0, 1, 0, ...NK), cf(0, -.5, 0, ...NK)], rarm: [cf(1, .5, 0, ...RT), cf(-.5, .5, 0, ...RT)], larm: [cf(-1, .5, 0, ...LT), cf(.5, .5, 0, ...LT)], rleg: [cf(1, -1, 0, ...RT), cf(.5, 1, 0, ...RT)], lleg: [cf(-1, -1, 0, ...LT), cf(-.5, 1, 0, ...LT)]};
const joint = (torso, n, a) => all(torso, JOINTS[n][0], rz(a), flip(JOINTS[n][1]));
const face = gl.createTexture(); { const im = new Image(); im.onload = () => { gl.bindTexture(gl.TEXTURE_2D, face); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, im); gl.generateMipmap(gl.TEXTURE_2D); if (frozen !== null) draw(frozen); }; gl.bindTexture(gl.TEXTURE_2D, face); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4)); im.src = RIG.face; }
let frozen = null;
const hat = lathe([[0, .50], [.50, .49], [.62, .42], [.69, .02], [1.10, -.17], [1.09, -.23], [.66, -.04]], 40), band = lathe([[.672, .20], [.70, .20], [.715, .03], [.68, .03]], 40), pail = lathe([[0, 0], [.46, 0], [.6, .95], [.65, .95], [.65, 1], [.56, 1], [.44, .12], [0, .12]]), cone = lathe([[0, 1], [1, 0], [0, 0]], 9), tail = lathe([[0, 0], [1, 1], [0, .72]], 12);

// --- shaders
const SKY = `
uniform float T;uniform vec3 moon;
float h21(vec2 p){p=fract(p*vec2(123.34,345.45));p+=dot(p,p+34.345);return fract(p.x*p.y);}
float vn(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h21(i),h21(i+vec2(1,0)),f.x),mix(h21(i+vec2(0,1)),h21(i+1.),f.x),f.y);}
vec3 sky(vec3 d,float stars){float y=max(d.y,0.);vec3 c=mix(vec3(.60,.36,.46),vec3(.27,.20,.44),smoothstep(0.,.07,y));c=mix(c,vec3(.085,.07,.20),smoothstep(.04,.19,y));c=mix(c,vec3(.03,.026,.085),smoothstep(.16,.5,y));
float a=max(dot(d,moon),0.);c+=step(-.5,stars)*vec3(.95,.80,.86)*(pow(a,900.)*.5+pow(a,70.)*.16+pow(a,9.)*.10);c=mix(c,vec3(1.,.95,.90),smoothstep(.99976,.9998,a)*max(stars,0.));
if(stars>.5){vec2 u=vec2(atan(d.x,-d.z)*78.,d.y*90.);vec2 i=floor(u),f=fract(u)-.5;float r=h21(i);vec2 o=(vec2(h21(i+7.),h21(i+13.))-.5)*.7;float s=smoothstep(.085*fract(r*91.)+.03,0.,length(f-o))*step(.62,r);c+=s*smoothstep(.05,.16,y)*(.45+.55*sin(T*1.4+r*80.)*sin(T*.6+r*31.))*vec3(.9,.9,1.);}
float k=smoothstep(.02,.07,y)*(1.-smoothstep(.20,.34,y));if(k>0.){vec2 u=vec2(atan(d.x,-d.z)*7.+T*.022,d.y*34.);float n=.5*vn(u)+.3*vn(u*2.3+T*.03)+.2*vn(u*5.1);n=smoothstep(.50,.78,n)*k;c=mix(c,mix(vec3(.56,.40,.60),vec3(1.,.72,.72),pow(a,14.)),n*.55);}
if(stars>.5){float q=floor(T/9.),s=fract(T/9.)*9.;vec2 u=vec2(atan(d.x,-d.z),d.y)-vec2(-.42+.5*h21(vec2(q,3.)),.30-.06*h21(vec2(q,9.)))-vec2(.30,-.09)*s;vec2 e=normalize(vec2(.30,-.09));float l=dot(u,e),w=abs(dot(u,vec2(-e.y,e.x)));c+=vec3(.9,.9,1.)*smoothstep(.0016,0.,w)*smoothstep(-.10,0.,l)*step(l,0.)*smoothstep(0.,.15,s)*smoothstep(.95,.5,s);}
return c;}`;
const V3 = '#version 300 es\nprecision highp float;precision highp sampler2DShadow;';
const program = (v, f) => { const p = gl.createProgram(); for (const [t, s] of [[gl.VERTEX_SHADER, v], [gl.FRAGMENT_SHADER, f]]) { const o = gl.createShader(t); gl.shaderSource(o, V3 + s); gl.compileShader(o); if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw gl.getShaderInfoLog(o); gl.attachShader(p, o); } gl.linkProgram(p); const u = {}; for (let i = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i--;) { const n = gl.getActiveUniform(p, i).name; u[n] = gl.getUniformLocation(p, n); } return {p, u}; };
const solid = program(`layout(location=0)in vec3 P;layout(location=1)in vec3 N;layout(location=2)in vec2 U;uniform mat4 VP,W,L;out vec2 uv;out vec3 w,n;out vec4 s;void main(){uv=U;vec4 q=W*vec4(P,1);w=q.xyz;n=transpose(inverse(mat3(W)))*N;s=L*q;gl_Position=VP*q;}`,
`in vec2 uv;in vec3 w,n;in vec4 s;uniform sampler2D Face;uniform float decal;uniform vec3 C,eye,lamp;uniform float glow,wood,clip;uniform sampler2DShadow S;${SKY}out vec4 o;void main(){if(w.y*clip<-.001)discard;vec3 N=normalize(n),E=normalize(eye-w);if(dot(N,E)<0.)N=-N;
float sh=0.;vec3 q=s.xyz*.5+.5;for(int i=-1;i<2;i++)for(int j=-1;j<2;j++)sh+=texture(S,vec3(q.xy+vec2(i,j)*.0009,q.z-.0022));sh/=9.;if(max(abs(q.x-.5),abs(q.y-.5))>.49)sh=1.;
vec3 c=C;if(decal>0.){vec4 q=texture(Face,uv);c=mix(c,q.rgb,q.a);}if(wood>0.){float g=sin(w.x*3.+sin(w.z*21.)*1.3+sin(w.x*.7)*4.)*.5+.5;c*=.84+.16*g;}
vec3 l=mix(vec3(.26,.22,.28),vec3(.42,.40,.60),N.y*.5+.5);l+=vec3(1.02,.90,.84)*max(dot(N,vec3(-.655,.436,.617)),0.)*(.25+.75*sh);
vec3 k=lamp-w;float d=dot(k,k);l+=vec3(1.5,.78,.32)*max(dot(N,normalize(k))*.75+.25,0.)*9./(5.+d);
float r=pow(1.-max(dot(N,E),0.),3.);c=c*l+r*vec3(.55,.38,.62)*.45*(N.y*.4+.6);c=mix(c,C,glow);
float f=1.-exp(-max(length(w-eye)-42.,0.)*.016);vec3 v=normalize(w-eye);v.y=.02;c=mix(c,sky(normalize(v),-1.),f);o=vec4(c,1);}`);
const depth = program(`layout(location=0)in vec3 P;uniform mat4 L,W;void main(){gl_Position=L*W*vec4(P,1);}`, `void main(){}`);
const back = program(`uniform mat4 I;out vec3 d;void main(){vec2 p=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);d=(I*vec4(p,0,1)).xyz;gl_Position=vec4(p,.99999,1);}`, `in vec3 d;${SKY}out vec4 o;void main(){vec3 c=sky(normalize(d),1.);c+=(h21(gl_FragCoord.xy)-.5)/255.;o=vec4(c,1);}`);
const water = program(`uniform mat4 VP;uniform vec3 eye;out vec3 w;void main(){vec2 p=vec2(gl_VertexID&1,gl_VertexID>>1)*2.-1.;w=vec3(p.x*190.,0,p.y*190.-90.);gl_Position=VP*vec4(w,1);}`,
`in vec3 w;uniform vec3 eye,lamp,ring;uniform vec2 R;uniform float fade;uniform sampler2D Q;${SKY}out vec4 o;
vec2 wave(vec2 p){vec2 g=vec2(0);float a=.030;for(int i=0;i<6;i++){float t=float(i)*2.4+.5;vec2 k=vec2(cos(t),sin(t))*(.55*pow(1.62,float(i)));g+=k*a*cos(dot(k,p)+T*(.55+.22*float(i)));a*=.56;}return g;}
void main(){float D=length(w-eye);vec2 g=wave(w.xz)*1.15/(1.+max(D-30.,0.)*.02);vec2 b=w.xz-ring.xy;float d=length(b),e=exp(-d*.62);g+=b/max(d,.05)*sin(d*7.-T*3.2)*(.035+.16*ring.z)*e*smoothstep(0.,.25,d);
vec3 N=normalize(vec3(-g.x,1,-g.y)),V=normalize(w-eye),r=reflect(V,N);r.y=abs(r.y);float F=.05+.95*pow(1.-max(dot(-V,N),0.),4.);
vec3 c=mix(vec3(.030,.035,.10),vec3(.05,.07,.16),.5+.5*sin(w.x*.1));vec3 s=sky(r,0.);vec2 u=gl_FragCoord.xy/R+vec2(g.x,abs(g.y)*.5)*.42;vec4 q=texture(Q,u);s=mix(s,q.rgb/max(q.a,.01),clamp(q.a,0.,1.));c=mix(c,s,clamp(F*1.05+.16,0.,1.));
vec3 h=normalize(normalize(moon)-V);c+=vec3(1.,.82,.84)*pow(max(dot(N,h),0.),420.)*.6;
vec3 k=lamp-w;c+=vec3(1.,.5,.18)*.5/(3.+dot(k,k));c+=vec3(.7,.6,.85)*smoothstep(.82,1.,sin(d*7.-T*3.2))*e*(.06+.25*ring.z);
float f=1.-exp(-max(D-44.,0.)*.017);vec3 v=V;v.y=.015;c=mix(c,sky(normalize(v),-1.),f);c=mix(c,vec3(.027,.024,.059),smoothstep(fade,0.,gl_FragCoord.y/R.y));o=vec4(c,1);}`);
const mote = program(`layout(location=0)in vec4 P;uniform mat4 VP;uniform float T,px;out float a;void main(){vec3 p=P.xyz+vec3(sin(T*.21+P.w*9.),sin(T*.33+P.w*23.)*.5,cos(T*.17+P.w*14.))*.9;a=pow(.5+.5*sin(T*(.5+fract(P.w*7.)*.6)+P.w*40.),3.);gl_Position=VP*vec4(p,1);gl_PointSize=px*(.10+.10*fract(P.w*13.))/gl_Position.w;}`, `in float a;out vec4 o;void main(){float d=length(gl_PointCoord-.5)*2.;float g=pow(max(1.-d,0.),2.6)+smoothstep(.2,.08,d);o=vec4(vec3(1.,.78,.45)*g*a*.9,0);}`);
let seed = 7; const rnd = () => (seed = seed * 16807 % 2147483647) / 2147483647;
const motes = gl.createVertexArray(); gl.bindVertexArray(motes); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(Array.from({length: 46}, () => [-16 + rnd() * 30, .5 + rnd() * 5, -14 + rnd() * 20, rnd()]).flat()), gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 0, 0);
const empty = gl.createVertexArray();

// --- targets
const SM = 2048, shadow = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, shadow); gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, SM, SM);
for (const [k, v] of [[gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE], [gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
const shadowFb = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, shadowFb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, shadow, 0); gl.drawBuffers([gl.NONE]);
const mirror = gl.createTexture(), mirrorFb = gl.createFramebuffer(), mirrorZ = gl.createRenderbuffer(); let mw = 0, mh = 0;
const resize = () => { const d = min(devicePixelRatio || 1, 1.75); cv.width = max(1, cv.clientWidth * d); cv.height = max(1, cv.clientHeight * d); mw = cv.width >> 1 || 1; mh = cv.height >> 1 || 1;
  gl.bindTexture(gl.TEXTURE_2D, mirror); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, mw, mh, 0, gl.RGBA, gl.UNSIGNED_BYTE, null); for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
  gl.bindRenderbuffer(gl.RENDERBUFFER, mirrorZ); gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT16, mw, mh); gl.bindFramebuffer(gl.FRAMEBUFFER, mirrorFb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, mirror, 0); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, mirrorZ); };

// --- the scene. He sits at the end of the dock facing -x; the water is y = 0.
const TOP = 1.7, LAMP = [3.9, 5.15, -1.5], SPOT = [-6.7, .05, 1.5];
const SKIN = [.97, .81, .19], SHIRT = [.05, .42, .70], PANTS = [.16, .25, .44], SLEEVE = [.80, .30, .26], VEST = [.50, .47, .27], POCKET = [.40, .37, .20], BOOT = [.20, .31, .25], KHAKI = [.80, .71, .48], CREAM = [.95, .88, .76], WOOD = [.50, .33, .27], DARK = [.07, .05, .10], CATCH = [[1, .55, .45], [.45, .85, 1], [1, .80, .35], [.75, .60, 1]];
const fixed = []; { const put = (s, m, c, o = {}) => fixed.push({s, m, c, ...o});
  for (let i = 0; i < 17; i++) put(box(.86, .2, 5.3, .05), all(at(.35 + i * .93, TOP - .1, 0), ry((rnd() - .5) * .02)), mul(WOOD, .88 + rnd() * .26), {wood: 1});
  for (const z of [-2.1, 2.1]) put(box(16, .3, .3, .06), at(8, TOP - .36, z), mul(WOOD, .62), {wood: 1});
  for (const x of [.7, 6, 11.3]) for (const z of [-2.35, 2.35]) { put(stick, all(at(x, .1, z), size(.24, 3.2, .24)), mul(WOOD, .72), {wood: 1}); put(stick, all(at(x, 1.74, z), size(.28, .1, .28)), CREAM); }
  put(box(.24, 4.1, .24, .05), at(4.7, 3.7, -1.5), mul(WOOD, .7), {wood: 1}); put(box(1.3, .18, .18, .05), at(4.2, 5.72, -1.5), mul(WOOD, .7), {wood: 1});
  put(pail, at(3.2, TOP, 1.15), [.42, .52, .70]);
  put(box(1.3, .62, .85, .09), all(at(5.6, TOP + .31, .9), ry(.25)), [.80, .36, .40]); put(box(1.34, .22, .89, .08), all(at(5.6, TOP + .7, .9), ry(.25)), [.93, .48, .48]); put(box(.3, .12, .95, .04), all(at(5.6, TOP + .58, .9), ry(.25)), CREAM);
  for (const [x, z, w, h, d] of [[-34, -74, 30, 8, 9], [4, -92, 44, 12, 10], [46, -78, 34, 9.5, 9], [-78, -70, 30, 7, 9], [84, -66, 30, 8, 9]]) put(ball, all(at(x, -1, z), size(w, h, d)), [.13, .12, .25]);
  put(ball, all(at(-15, -.5, -27), size(7.5, 1.7, 4)), [.20, .20, .28]); for (const [x, z, h] of [[-18.2, -27, 5.2], [-16, -28.4, 7.4], [-13.4, -27, 6], [-11.2, -27.6, 4.2]]) { put(stick, all(at(x, 1.2, z), size(.2, 2, .2)), mul(WOOD, .6)); for (let k = 0; k < 3; k++) put(cone, all(at(x, 1.5 + h * .22 * k, z), size(1.7 - k * .42, h * .42, 1.7 - k * .42)), [.12, .22 + k * .02, .27]); }
  put(ball, all(at(20, -.5, -16), size(8, 1.9, 5)), [.20, .20, .28]); for (const [x, z, h] of [[15.5, -16, 5], [17.4, -17.5, 7.6], [19.6, -16, 6.2]]) { put(stick, all(at(x, 1.2, z), size(.2, 2, .2)), mul(WOOD, .6)); for (let k = 0; k < 3; k++) put(cone, all(at(x, 1.5 + h * .22 * k, z), size(1.7 - k * .42, h * .42, 1.7 - k * .42)), [.12, .22 + k * .02, .27]); }
  for (const [x, z, s] of [[-3.6, -4.2, .62], [-4.6, -4.7, .42], [9.5, 4.3, .55]]) put(ball, all(at(x, .04, z), size(s, .035, s * .9)), [.20, .44, .36]);
}
const REEDS = Array.from({length: 30}, (_, i) => [(i < 20 ? -21 : 15) + rnd() * 7, 1.1 + rnd() * 1.8, (i < 20 ? .5 : 3.2) + rnd() * 3, rnd() * 6]);
const LOOP = 24;
const pose = t => {
  const out = [], put = (s, m, c, o = {}) => out.push({s, m, c, ...o}), n = floor(t / LOOP), p = t % LOOP;
  const nib = ease(p, 13.2, 13.35) * (1 - ease(p, 13.5, 13.8)) * .5 + ease(p, 14.2, 14.3) * (1 - ease(p, 14.45, 14.7)) * .6, bite = ease(p, 15.1, 15.3) * (1 - ease(p, 17.1, 17.5)), lift = ease(p, 15.2, 15.9) * (1 - ease(p, 19.2, 20.4)), wind = ease(p, 20.6, 21.3) * (1 - ease(p, 21.35, 21.7)), cheer = ease(p, 18.9, 19.3) * (1 - ease(p, 20, 20.6));
  const br = sin(t * 1.5), lean = .02 * br + .13 * lift + .10 * wind, arm = PI / 2 - .05 + .02 * br + .32 * lift + .5 * wind;
  // Roblox's sitting pose: hips at 90 degrees. The torso leans from the seat.
  const torso = all(at(1.1, TOP, 0), rz(-lean), at(0, 1.5, 0), ry(PI / 2)), larm = joint(torso, 'larm', -arm), yaw = .60 + .28 * sin(t * .31) + .12 * sin(t * .73 + 1);
  const wear = (m, list) => { for (const [w, h, d, x, y, z, c, e] of list) put(box(w, h, d, e || .05), M(m, at(x, y, z)), c); };
  put(PARTS.torso, torso, SLEEVE); wear(torso, [[2.08, 1.72, 1.1, 0, .1, 0, VEST], [2.12, .16, 1.14, 0, -.72, 0, POCKET], [.62, .5, .14, -.55, -.3, -.56, POCKET], [.62, .5, .14, .55, -.3, -.56, POCKET], [.5, .36, .12, -.55, .42, -.56, POCKET], [.12, .5, .6, -1.04, -.36, 0, POCKET], [.12, 1.7, .06, 0, .1, -.56, KHAKI, .02]]);
  const head = M(joint(torso, 'head', mix([yaw], [.5], max(bite, lift))[0]), rx(.05 * sin(t * .5) + .10 * bite + .08 * lift)), cap = all(head, at(0, .40, .03), rx(.13)); put(PARTS.head, head, SKIN, {decal: 1}); put(hat, cap, KHAKI); put(band, cap, [.55, .20, .18]); put(ball, all(cap, at(-.52, .12, -.50), size(.09)), [1, .45, .2], {glow: .2}); put(ball, all(cap, at(-.60, .10, -.36), size(.05, .11, .05)), [.5, .9, 1], {glow: .2});
  const sleeve = m => wear(m, [[1.07, 1.2, 1.07, 0, .43, 0, SLEEVE], [1.11, .16, 1.11, 0, -.16, 0, [.62, .21, .19]]]); put(PARTS.larm, larm, SKIN); sleeve(larm);
  for (const [n, s] of [['rleg', 1], ['lleg', -1]]) { const m = joint(torso, n, s * (PI / 2 - lean - .02 + .10 * sin(t * 1.5 + s * 1.3))); put(PARTS[n], m, PANTS); wear(m, [[1.08, .95, 1.08, 0, -.5, 0, BOOT], [1.12, .14, 1.12, 0, -.06, 0, [.28, .40, .32]], [1.06, .5, .4, 0, -.72, -.62, BOOT, .12], [1.1, .14, 1.5, 0, -1.02, -.16, [.10, .12, .13]]]); }
  // rod
  const ang = .30 + .02 * sin(t * .9) + .24 * lift + .38 * wind - .10 * nib, gm = M(larm, at(0, -.8, 0)), grip = [gm[12], gm[13], gm[14]], dir = norm([-cos(ang), sin(ang), 0]), butt = add(grip, mul(dir, -.75)), load = .25 + 1.5 * bite + .5 * nib + .35 * lift;
  const rod = u => add(add(butt, mul(dir, 6.3 * u)), [0, -load * u * u * .8, 0]), tip = rod(1);
  for (let i = 0; i < 12; i++) { const w = .085 - .0056 * i; put(stick, span(rod(i / 12), rod((i + 1.06) / 12), w), i < 2 ? CREAM : [.60, .38, .30]); } put(stick, span(rod(.0), rod(.2), .095), [.22, .16, .26]); const reel = add(rod(.19), [0, -.24, 0]); put(stick, span(add(reel, [0, 0, -.2]), add(reel, [0, 0, .2]), .2), [.80, .78, .90]); const cr = t * (bite > .1 || lift > .1 ? 9 : 0); put(ball, all(at(reel[0] + cos(cr) * .2, reel[1] + sin(cr) * .2, reel[2] + .34), size(.08)), CREAM);
  // the other arm rests, then helps with the reel
  const rarm = joint(torso, 'rarm', .95 + .05 * br + .55 * max(bite, lift) + .12 * sin(cr) * bite); put(PARTS.rarm, rarm, SKIN); sleeve(rarm);
  REEDS.forEach(([x, h, z, o], i) => { const w = (.16 * sin(t * .9 + x * .35) + .07 * sin(t * 2.1 + o)) * h * .5, m = [x + w * .3, h * .5, z], e = [x + w, h, z]; put(stick, span([x, -.2, z], m, .04), [.24, .36, .34]); put(stick, span(m, e, .03), [.24, .36, .34]); if (i % 3 == 0) put(ball, all(at(...e), rz(-w * .4), size(.1, .34, .1)), [.34, .22, .20]); });
  // what the line is holding: float, fish, then a new cast
  const wob = .05 * sin(t * 1.7), rest = [SPOT[0], .06 + wob - .34 * nib, SPOT[2]], run = [SPOT[0] + 1.6 * ease(p, 15.3, 17.2) + .35 * sin(t * 6) * bite, .02 - .3 * bite, SPOT[2] + .7 * sin(t * 4.1) * bite], hang = add(tip, [.15 * sin(t * 2.2), -1.3, .1 * sin(t * 1.9)]), bucket = [3.2, TOP + 1.9, 1.15];
  let F = rest, fish = 0; if (p >= 15.1) F = mix(rest, run, ease(p, 15.1, 15.3)); if (p >= 15.3) fish = ease(p, 15.3, 15.6);
  if (p >= 17.2) { const k = ease(p, 17.2, 18.7); F = mix(run, bucket, k); F[1] += 4.3 * k * (1 - k) * 2; F[2] += 2.0 * k * (1 - k) * 2; } if (p >= 18.7) { fish = 1 - ease(p, 18.75, 19.1); F = mix(bucket, hang, ease(p, 19.1, 20.3)); } if (p >= 21.45) { const k = min(1, (p - 21.45) / 1.15); F = mix(hang, rest, k); F[1] += 3.4 * k * (1 - k); }
  put(ball, all(at(...F), size(.19)), [1, .38, .40]); put(ball, all(at(F[0], F[1] + .09, F[2]), size(.165)), [1, .97, .95]); put(stick, span(F, add(F, [0, .42, 0]), .03), CREAM);
  const top = add(F, [0, .4, 0]), sag = p > 15 && p < 19 ? .05 : .9; for (let i = 0, a = tip; i < 18; i++) { const u = (i + 1) / 18, b = mix(tip, top, u); b[1] -= sag * 4 * u * (1 - u) * .5; put(stick, span(a, b, .018), [.86, .84, .95], {glow: .55, thin: 1}); a = b; }
  if (fish > .02 && p > 16.9) { const c = CATCH[n % 4], w = sin(t * 17) * .35 * (p < 18.7 ? 1 : .3), m = all(at(F[0], F[1] - .62, F[2]), rz(.1 + w * .3), ry(w), size(fish)); put(ball, all(m, size(.27, .52, .17)), c, {glow: .25}); put(tail, all(m, at(0, -.42, 0), rx(PI), size(.30, .42, .07)), mul(c, .85), {glow: .2}); for (const z of [-.14, .14]) put(ball, all(m, at(-.1, .26, z), size(.05)), DARK); }
  // lantern
  const sw = all(at(LAMP[0] - .1, 5.64, LAMP[2]), rz(.05 * sin(t * .9)), rx(.04 * sin(t * .7))); put(stick, all(sw, at(0, -.14, 0), size(.02, .3, .02)), DARK); put(stick, all(sw, at(0, -.32, 0), size(.27, .1, .27)), [.2, .15, .22]); put(ball, all(sw, at(0, -.62, 0), size(.27, .33, .27)), [1, .80 + .02 * sin(t * 7), .47], {glow: 1}); put(stick, all(sw, at(0, -.93, 0), size(.2, .08, .2)), [.2, .15, .22]);
  const splash = max(exp(-max(0, p - 22.6) * 2.2) * (p > 22.55), bite, nib, exp(-max(0, p - 17.25) * 2) * (p > 17.2)); return {out, ring: [p > 15.1 && p < 19 ? run[0] : SPOT[0], p > 15.1 && p < 19 ? run[2] : SPOT[2], splash]};
};

const MOON = norm([.104, .062, -1]), SUN = [-.655, .436, .617], LV = look(add(mul(SUN, 24), [0, 2, 0]), [0, 2, 0]), LP = [1 / 11, 0, 0, 0, 0, 1 / 11, 0, 0, 0, 0, -2 / 50, 0, 0, 0, -1, 1], LM = M(LP, LV);
let mx = 0, my = 0, cx = 0, cy = 0;
const items = (pr, list, skipThin) => { for (const q of list) { if (skipThin && q.thin) continue; gl.uniformMatrix4fv(pr.u.W, false, q.m); if (pr === solid) { gl.uniform3fv(pr.u.C, q.c); gl.uniform1f(pr.u.glow, q.glow || 0); gl.uniform1f(pr.u.wood, q.wood || 0); gl.uniform1f(pr.u.decal, q.decal || 0); } gl.bindVertexArray(q.s.a); gl.drawElements(gl.TRIANGLES, q.s.n, gl.UNSIGNED_SHORT, 0); } };
const draw = t => {
  const W = cv.width, H = cv.height, a = W / H, tall = a < .95, {out, ring} = pose(t), list = fixed.concat(out);
  const eye = [-1 + cx * 1.6 + .4 * sin(t * .11), 5.6 - cy * .9, 36], dist = tall ? 1.6 : 1, e = add([-1, 2.4, 0], mul(sub(eye, [-1, 2.4, 0]), dist)), V = look(e, [-1, 2.5, 0]), f = 1 / Math.tan((tall ? .50 : .62) / 2), near = .5, far = 320;
  // slides the picture so he sits to the right of the words, or below them on a phone
  const ox = tall ? .30 : .40 - max(0, 1.6 - a) * .25, oy = tall ? -.50 : -.38, P = [f / a, 0, 0, 0, 0, f, 0, 0, -ox, -oy, -(far + near) / (far - near), -1, 0, 0, -2 * far * near / (far - near), 0], VP = M(P, V);
  gl.enable(gl.DEPTH_TEST); gl.disable(gl.BLEND);
  gl.bindFramebuffer(gl.FRAMEBUFFER, shadowFb); gl.viewport(0, 0, SM, SM); gl.clear(gl.DEPTH_BUFFER_BIT); gl.useProgram(depth.p); gl.uniformMatrix4fv(depth.u.L, false, LM); items(depth, list, true);
  const scene = (vp, ey, clip) => { gl.useProgram(solid.p); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, shadow); gl.uniform1i(solid.u.S, 0); gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, face); gl.uniform1i(solid.u.Face, 1); gl.activeTexture(gl.TEXTURE0); gl.uniformMatrix4fv(solid.u.VP, false, vp); gl.uniformMatrix4fv(solid.u.L, false, LM); gl.uniform3fv(solid.u.eye, ey); gl.uniform3fv(solid.u.lamp, [LAMP[0], LAMP[1] - .1, LAMP[2]]); gl.uniform3fv(solid.u.moon, MOON); gl.uniform1f(solid.u.clip, clip); gl.uniform1f(solid.u.T, t); items(solid, list); };
  gl.bindFramebuffer(gl.FRAMEBUFFER, mirrorFb); gl.viewport(0, 0, mw, mh); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); scene(M(VP, size(1, -1, 1)), [e[0], -e[1], e[2]], 1);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, W, H); gl.clear(gl.DEPTH_BUFFER_BIT);
  // sky: invert the projection by hand, the view is only a turn
  const inv = new Float32Array(16); for (let r = 0; r < 3; r++) { inv[r] = V[r * 4] * a / f; inv[4 + r] = V[r * 4 + 1] / f; inv[12 + r] = -V[r * 4] * ox * a / f - V[r * 4 + 1] * oy / f - V[r * 4 + 2]; }
  gl.useProgram(back.p); gl.bindVertexArray(empty); gl.disable(gl.DEPTH_TEST); gl.uniformMatrix4fv(back.u.I, false, inv); gl.uniform1f(back.u.T, t); gl.uniform3fv(back.u.moon, MOON); gl.drawArrays(gl.TRIANGLES, 0, 3); gl.enable(gl.DEPTH_TEST);
  scene(VP, e, 0);
  gl.useProgram(water.p); gl.bindVertexArray(empty); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, mirror); gl.uniform1i(water.u.Q, 0); gl.uniformMatrix4fv(water.u.VP, false, VP); gl.uniform3fv(water.u.eye, e); gl.uniform3fv(water.u.lamp, LAMP); gl.uniform3fv(water.u.ring, ring); gl.uniform2f(water.u.R, W, H); gl.uniform1f(water.u.T, t); gl.uniform1f(water.u.fade, .13); gl.uniform3fv(water.u.moon, MOON); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE); gl.depthMask(false); gl.useProgram(mote.p); gl.bindVertexArray(motes); gl.uniformMatrix4fv(mote.u.VP, false, VP); gl.uniform1f(mote.u.T, t); gl.uniform1f(mote.u.px, H * f); gl.drawArrays(gl.POINTS, 0, 46); gl.depthMask(true); gl.disable(gl.BLEND);
};
let t = 3, last = 0, seen = true, paused = false;
const btn = document.getElementById('pause'); btn.hidden = false; btn.onclick = () => { paused = !paused; btn.textContent = paused ? 'Play' : 'Pause'; btn.setAttribute('aria-label', paused ? 'Play the animation' : 'Pause the animation'); };
const loop = n => { const dt = min(.05, (n - last) / 1000 || 0); last = n; if (seen && !paused) { t += dt; cx += (mx - cx) * min(1, dt * 2); cy += (my - cy) * min(1, dt * 2); draw(t); } requestAnimationFrame(loop); };
addEventListener('pointermove', e => { if (e.pointerType === 'mouse' && !still) { mx = e.clientX / innerWidth - .5; my = e.clientY / innerHeight - .5; } }, {passive: true});
new ResizeObserver(() => { resize(); draw(t); }).observe(cv);
new IntersectionObserver(e => seen = e[0].isIntersecting).observe(cv);
cv.addEventListener('webglcontextlost', e => { e.preventDefault(); seen = false; cv.style.visibility = 'hidden'; });
if (/[?&]t=/.test(location.search)) { t = frozen = +new URLSearchParams(location.search).get('t'); resize(); draw(t); window.sceneTest = (n = 60) => { const a = performance.now(); for (let i = 0; i < n; i++) draw(i * .4); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4)); return (performance.now() - a) / n; }; } else requestAnimationFrame(loop);
})();
