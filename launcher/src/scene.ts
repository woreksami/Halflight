// Sky, moon and sea drawn per pixel, in greys. The moon's position is a spring, never a jump.
const FRAG = `precision highp float;
uniform vec2 R;uniform vec2 S;uniform float T,U,H,Q;
float h1(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float ns(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*f*(f*(f*6.-15.)+10.);
 return mix(mix(h1(i),h1(i+vec2(1,0)),f.x),mix(h1(i+vec2(0,1)),h1(i+vec2(1,1)),f.x),f.y);}
const mat2 M=mat2(.8,.6,-.6,.8);
float fbm(vec2 p){float a=.5,s=0.;for(int i=0;i<5;i++){s+=a*ns(p);p=M*p*2.03+7.1;a*=.5;}return s;}
vec3 glow(){return mix(vec3(.50),vec3(.74),smoothstep(0.,.9,U));}
// p: x in screen heights, y above the horizon in screen heights
vec3 air(vec2 p){
 float y=max(p.y,0.)/(1.-H);
 vec3 zen=mix(vec3(.0035),vec3(.0055),U),mid=mix(vec3(.0065),vec3(.013),U),hor=mix(vec3(.017),vec3(.036),U);
 vec3 c=mix(hor,mid,smoothstep(0.,.42,y));c=mix(c,zen,smoothstep(.18,1.05,y));
 vec2 d=p-S;float r=length(d*vec2(.62,1.));
 c+=glow()*(.085*exp(-r*6.)+mix(.07,.035,U)*exp(-abs(d.x)*1.9)*exp(-p.y*7.));
 return c;}
vec3 sky(vec2 p){
 vec3 c=air(p);float d=length(p-S),rad=.046,aa=1.4/R.y;
 vec3 w=glow();
 float disc=smoothstep(rad+aa,rad-aa,d);
 c+=w*(.30*exp(-max(d-rad,0.)*30.)+.07*exp(-max(d-rad,0.)*9.));
 c=mix(c,vec3(mix(1.5,2.9,U)*(1.-.18*smoothstep(0.,rad,d))*(1.-.52*smoothstep(.42,.70,fbm((p-S)*34.+9.)))),disc);
 // thin, high cloud on a flat ceiling, so it gathers towards the horizon
 vec2 q=vec2(p.x-.9,1.)/(p.y+.16);q.x*=.55;q+=vec2(T*.006,T*.002);
 float n=fbm(q*1.35+fbm(q*.7)*1.1),k=smoothstep(.50,.86,n)*smoothstep(0.,.10,p.y)*.80;
 float near=exp(-d*2.6);
 vec3 lit=mix(air(p)*1.25+vec3(.006),w*mix(.16,.24,U),near*.85+.06)+w*.16*near*smoothstep(.62,.5,n);
 c=mix(c,lit,k*(1.-disc*.75));
 return c;}
vec2 slope(vec2 w,float lod){
 vec2 s=vec2(0);float a=1.,f=1.;
 for(int i=0;i<4;i++){float fi=float(i);vec2 p=w*f+vec2(T*(.16+.07*fi),T*(.34-.05*fi));float e=.18;
  float o=ns(p);s+=a*vec2(ns(p+vec2(e,0))-o,ns(p+vec2(0,e))-o)/e*exp(-lod*f*.055);
  w=M*w;f*=1.9;a*=.62;}
 return s;}
vec3 sea(vec2 p,float t){
 float z=.16/(t+.004);vec2 w=vec2((p.x-.9)*z*9.,z*13.);
 vec2 n=slope(w,z);
 vec2 m=vec2(p.x+n.x*.030,abs(t*1.05+n.y*.085)+.004);
 float fr=mix(.92,.30,smoothstep(0.,.40,t));
 vec3 deep=mix(vec3(.004),vec3(.006),U);
 vec3 c=mix(deep,air(m),fr*.86);
 // moon glitter: facets that happen to mirror the disc
 float along=(p.x-S.x+n.x*.11)/(.028+t*.16);
 float g=exp(-along*along)*smoothstep(.10,.62,n.y*1.15+n.x*.35+.26*exp(-t*9.));
 c+=glow()*mix(vec3(1.),vec3(1.2),U)*g*mix(1.1,.34,smoothstep(0.,.36,t))*fr;
 c+=glow()*.05*exp(-along*along*.16)*exp(-t*3.2);
 return c;}
void main(){
 vec2 f=gl_FragCoord.xy/R.y;float y=f.y-H;vec3 c;
 // far coast, low and hazy
 float land=.006+.020*fbm(vec2(f.x*3.1+4.,1.))*smoothstep(.05,.5,abs(f.x-S.x)+.22)+.004*ns(vec2(f.x*46.,2.));
 land*=smoothstep(1.75,.15,f.x)*.9+.1;
 if(y>0.){vec2 p=vec2(f.x,y);c=sky(p);
  float l=smoothstep(land+1./R.y,land-1./R.y,y);c=mix(c,mix(air(vec2(f.x,.02))*.42,vec3(.006),.35),l*.86);
 }else c=sea(f,-y);
 c=mix(c,air(vec2(f.x,.004)),.55*exp(-abs(y)*95.)*(1.-smoothstep(0.,land,y)*step(0.,y)));
 c*=Q;c=c*(2.51*c+.03)/(c*(2.43*c+.59)+.14);c=pow(clamp(c,0.,1.),vec3(1./2.2));
 gl_FragColor=vec4(c+(h1(gl_FragCoord.xy+fract(T)*61.)-.5)/160.,1.);}`

export type Scene = ReturnType<typeof createScene>
type Place = { x: number; y: number }

const HORIZON = 0.4

/** Throws when WebGL is missing. `stops` are the presets along the sun's path. */
export function createScene(canvas: HTMLCanvasElement, stops: number, onMove: (pos: number, at: Place) => void, onSize: () => void) {
  const gl = canvas.getContext('webgl', { antialias: false, alpha: false, powerPreference: 'low-power' })
  if (!gl) throw new Error('WebGL is not available')
  const still = matchMedia('(prefers-reduced-motion: reduce)')
  const program = gl.createProgram()!
  for (const [type, source] of [
    [gl.VERTEX_SHADER, 'attribute vec2 a;void main(){gl_Position=vec4(a,0,1);}'], [gl.FRAGMENT_SHADER, FRAG],
  ] as const) {
    const shader = gl.createShader(type)!
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? 'Shader')
    gl.attachShader(program, shader)
  }
  gl.linkProgram(program)
  gl.useProgram(program)
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  const corner = gl.getAttribLocation(program, 'a')
  gl.enableVertexAttribArray(corner)
  gl.vertexAttribPointer(corner, 2, gl.FLOAT, false, 0, 0)
  const [R, S, T, U, H, Q] = ['R', 'S', 'T', 'U', 'H', 'Q'].map(name => gl.getUniformLocation(program, name))

  const last = stops - 1
  let width = 1, height = 1, pos = 0, speed = 0, goal = 0, held = false
  let sink = 0, sinkGoal = 0, previous = 0, request = 0, time = 20, on = false

  const at = (u: number): Place => {
    const t = Math.max(-0.04, Math.min(1.03, u / last))
    return { x: width * (0.4 + 0.42 * t), y: height * (1 - HORIZON) - height * 0.405 * Math.sin(t * Math.PI / 2) }
  }
  // The nearest point of the path, so dragging works in both directions.
  const along = (x: number, y: number): number => {
    let best = 0, distance = Infinity
    for (let i = 0; i <= 120; i++) {
      const u = i / 120 * last, p = at(u)
      const d = (p.x - x) ** 2 + ((p.y - y) * 0.8) ** 2
      if (d < distance) [distance, best] = [d, u]
    }
    return best
  }
  function size(): void {
    if (!canvas.clientWidth) return
    width = canvas.clientWidth
    height = canvas.clientHeight
    const scale = Math.min(devicePixelRatio || 1, 1.5)
    canvas.width = Math.round(width * scale)
    canvas.height = Math.round(height * scale)
    gl!.viewport(0, 0, canvas.width, canvas.height)
  }
  function paint(): void {
    const p = at(pos), y = p.y + sink * height * 0.62
    gl!.uniform2f(R, canvas.width, canvas.height)
    gl!.uniform2f(S, p.x / height, (height * (1 - HORIZON) - y) / height)
    gl!.uniform1f(T, time)
    gl!.uniform1f(U, Math.max(0, Math.min(1, pos / last)) * (1 - sink))
    gl!.uniform1f(H, HORIZON)
    gl!.uniform1f(Q, 1 - 0.45 * sink)
    gl!.drawArrays(gl!.TRIANGLES, 0, 3)
    onMove(pos, { x: p.x, y })
  }
  function step(seconds: number): void {
    const pull = held ? 420 : 95, drag = 2 * Math.sqrt(pull) * (held ? 1 : 0.8)
    const steps = Math.ceil(seconds / 0.004), h = seconds / steps
    for (let i = 0; i < steps; i++) {
      speed += (pull * (goal - pos) - drag * speed) * h
      pos += speed * h
    }
    sink += (sinkGoal - sink) * (1 - Math.exp(-seconds * 2.6))
  }
  function frame(now: number): void {
    request = 0
    const seconds = Math.min(0.05, (now - previous) / 1000 || 0.016)
    previous = now
    if (still.matches) {
      ;[pos, speed, sink] = [goal, 0, sinkGoal]
    } else {
      time += seconds
      step(seconds)
    }
    paint()
    // Once the sun is down the picture stands still and costs the game nothing.
    if (!(sinkGoal === 1 && sink > 0.995)) wake()
  }
  function wake(): void {
    if (!on || document.hidden || request) return
    request = requestAnimationFrame(frame)
  }
  document.addEventListener('visibilitychange', wake)
  new ResizeObserver(() => { size(); onSize(); if (on) paint() }).observe(canvas)
  size()
  return {
    at, along,
    set(u: number, jump = false) {
      goal = u
      if (jump) [pos, speed] = [u, 0]
      wake()
    },
    hold(value: boolean) { held = value },
    sink(value: number) { sinkGoal = value; wake() },
    run(value: boolean) {
      if (on === value) return
      on = value
      previous = performance.now()
      if (on) { size(); wake() } else { cancelAnimationFrame(request); request = 0 }
    },
    /** Where the sun comes to rest if it is let go now. */
    rest: () => Math.max(0, Math.min(last, Math.round(goal + Math.max(-0.45, Math.min(0.45, speed * 0.05))))),
  }
}
