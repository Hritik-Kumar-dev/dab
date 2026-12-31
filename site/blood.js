// Liquid blood, drawn on the GPU: a pool along the top edge, drips that swell,
// neck and let go, and drops that stretch as they fall.
(() => {
  const N = 12; // drips the shader can hold
  const vert = 'attribute vec2 a;void main(){gl_Position=vec4(a,0.,1.);}';
  const frag = `
precision highp float;
uniform vec2 size; uniform float dpr, time, base;
uniform vec4 drip[${N}];  // x, length, neck radius, bulb radius
uniform vec3 drop[${N}];  // x, y, radius  (radius 0: none)
uniform float stretch[${N}];

float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
  return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),f.x),f.y);}
float smin(float a,float b,float k){float h=clamp(.5+.5*(b-a)/k,0.,1.);return mix(b,a,h)-k*h*(1.-h);}
// a capsule whose two ends have their own radius
float taper(vec2 p,vec2 a,vec2 b,float ra,float rb){vec2 pa=p-a,ba=b-a;
  float h=clamp(dot(pa,ba)/max(dot(ba,ba),1e-4),0.,1.);
  float waist=1.-.34*sin(h*3.14159);
  return length(pa-ba*h)-mix(ra,rb,h)*waist;}

float scene(vec2 p){
  float edge=base+noise(vec2(p.x*.011,time*.05))*22.+noise(vec2(p.x*.037+7.,time*.09))*9.-12.;
  float d=p.y-edge;
  for(int i=0;i<${N};i++){
    vec4 q=drip[i];
    if(q.w>0. && abs(p.x-q.x)<110.){
      float wob=sin(p.y*.045+q.x)*1.6;
      vec2 pp=p+vec2(wob,0.);
      vec2 top=vec2(q.x,base-14.), tip=vec2(q.x,base+q.y);
      d=smin(d,taper(pp,top,tip,q.z*1.9,q.z),26.);
      d=smin(d,length((pp-tip)*vec2(1.,.82))-q.w,13.);
    }
    vec3 f=drop[i];
    if(f.z>0. && abs(p.x-f.x)<60.){
      float s=stretch[i];
      float c=taper(p,vec2(f.x,f.y-f.z*s*2.4),vec2(f.x,f.y),f.z*.12,f.z);
      d=smin(d,c,9.);
    }
  }
  return d;
}

// rounded surface: how tall the liquid stands this far inside its outline
float height(vec2 p){
  float R=19.;
  float t=clamp(-scene(p)/R,0.,1.);
  float h=R*sqrt(t*(2.-t));
  float flow=noise(p*vec2(.022,.009)-vec2(0.,time*.22))+.5*noise(p*vec2(.055,.024)-vec2(3.,time*.41));
  float pool=1.-smoothstep(base-6.,base+40.,p.y);
  float swell=noise(p*vec2(.009,.026)-vec2(time*.06,time*.05));
  return h+flow*5.*t*(1.-pool)+swell*13.*pool*t;
}

void main(){
  vec2 p=vec2(gl_FragCoord.x, size.y*dpr-gl_FragCoord.y)/dpr;
  float d=scene(p);
  if(d>34.){gl_FragColor=vec4(0.);return;}   // far from any liquid: nothing to draw
  float alpha=clamp(.5-d*dpr*.8,0.,1.);
  float shadow=0.;
  if(alpha<1.){
    float s=scene(p-vec2(2.,6.));
    shadow=.26*(1.-smoothstep(-8.,30.,s));   // a red glow on the dark page
  }
  vec3 col=vec3(0.);
  if(alpha>0.){
    float e=1.1;
    float hx=height(p+vec2(e,0.))-height(p-vec2(e,0.));
    float hy=height(p+vec2(0.,e))-height(p-vec2(0.,e));
    vec3 n=normalize(vec3(-hx/(2.*e),-hy/(2.*e),1.));
    float thick=clamp(-d/17.,0.,1.);
    // absorption: thin blood is bright, deep blood is nearly black red
    vec3 body=mix(vec3(.86,.022,.036),vec3(.33,.0,.014),smoothstep(0.,1.,thick));
    body*=.93+.14*noise(p*vec2(.008,.014)-vec2(0.,time*.07));
    vec3 key=normalize(vec3(-.5,-.62,.6));
    float diff=max(dot(n,key),0.);
    col=body*(.58+.6*diff);
    // light bleeding through the lower rim
    col+=vec3(.5,.02,.0)*pow(clamp(dot(n.xy,vec2(.35,.93)),0.,1.),2.)*(1.-thick*.6);
    vec3 r=reflect(vec3(0.,0.,-1.),n);
    // two soft windows of a studio, seen in the wet surface
    float win=smoothstep(.10,.0,abs(r.y+.56)-.09)*smoothstep(.22,.0,abs(r.x+.34)-.24);
    float strip=smoothstep(.05,.0,abs(r.x-.66)-.035)*smoothstep(.5,.1,abs(r.y+.05));
    float spec=pow(max(dot(r,key),0.),70.);
    float calm=1.-.65*(1.-smoothstep(base-16.,base+24.,p.y));
    col+=vec3(1.,.90,.89)*(spec*1.05+win*.55+strip*.28)*calm;
    float fres=pow(1.-clamp(n.z,0.,1.),3.);
    col=mix(col,vec3(.86,.34,.34),fres*.22);
    col*=1.-.34*smoothstep(.55,1.,1.-n.z)*(1.-diff);
  }
  float a=alpha+shadow*(1.-alpha);
  vec3 out3=col*alpha+vec3(.62,.0,.06)*shadow*(1.-alpha);
  out3+=(hash(p+time)-.5)/255.*a;
  gl_FragColor=vec4(out3,a);
}`;

  const still = matchMedia('(prefers-reduced-motion: reduce)');

  function start(canvas) {
    const gl = canvas.getContext('webgl', { premultipliedAlpha: true, antialias: false });
    if (!gl) return canvas.classList.add('flat');
    const prog = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, vert], [gl.FRAGMENT_SHADER, frag]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
        console.error(gl.getShaderInfoLog(s));
        return canvas.classList.add('flat');
      }
      gl.attachShader(prog, s);
    }
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return canvas.classList.add('flat');
    gl.useProgram(prog);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    const u = (n) => gl.getUniformLocation(prog, n);
    const loc = { size: u('size'), dpr: u('dpr'), time: u('time'), base: u('base'),
      drip: u('drip[0]'), drop: u('drop[0]'), stretch: u('stretch[0]') };

    // data-drips="x:length,..." with x as a fraction of the width
    const list = canvas.dataset.drips.split(',').slice(0, N).map((s, i) => {
      const [x, len] = s.split(':').map(Number);
      return { x, len, period: 6.5 + ((i * 37) % 50) / 10, offset: ((i * 61) % 100) / 100,
        lets: len > 90 };
    });
    const base = Number(canvas.dataset.base || 70);
    const drip = new Float32Array(N * 4), drop = new Float32Array(N * 3), stretch = new Float32Array(N);
    let w = 0, h = 0, dpr = 1, visible = true, frame = 0;

    function resize() {
      w = canvas.clientWidth; h = canvas.clientHeight;
      dpr = Math.min(devicePixelRatio || 1, 1.5);
      canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
      gl.viewport(0, 0, canvas.width, canvas.height);
      if (still.matches) draw(4200);
    }

    function draw(ms) {
      const t = ms / 1000, small = w < 700 ? .72 : 1;
      drip.fill(0); drop.fill(0);
      list.forEach((d, i) => {
        if (w < 700 && i % 2) return;
        const c = (t / d.period + d.offset) % 1;
        const x = d.x * w, max = w < 700 ? Math.min(d.len * small, 52) : d.len * small;
        const r = (7 + (d.len % 7)) * small;
        let len, bulb, neck = r * .78;
        if (!d.lets) {                       // short drips just breathe
          len = max * (.85 + .15 * Math.sin(t * .5 + i));
          bulb = r;
        } else if (w < 900 || c < .72) {     // fill: slow, then heavier and faster
          const g = w < 900 ? .5 + .5 * Math.sin(t * .6 + i) : c / .72;
          len = max * (.5 + .5 * g * g);
          bulb = r * (.85 + .6 * g);
          neck *= 1 - .45 * g * g;
        } else {                             // let go: the tail springs back
          const g = (c - .72) / .28;
          len = max * (.5 + .5 * Math.max(0, 1 - g * 3.2) ** 2) + Math.sin(g * 22) * 6 * (1 - g);
          bulb = r * (.85 + .1 * g);
          const sec = g * .28 * d.period;
          const y = base + max + 8 + 430 * sec * sec;
          if (y < h + 60) {
            drop.set([x, y, r * 1.12], i * 3);
            stretch[i] = Math.min(1.7, .5 + sec * 1.1);
          }
        }
        drip.set([x, len, neck, bulb], i * 4);
      });
      gl.uniform2f(loc.size, w, h);
      gl.uniform1f(loc.dpr, dpr);
      gl.uniform1f(loc.time, t);
      gl.uniform1f(loc.base, base);
      gl.uniform4fv(loc.drip, drip);
      gl.uniform3fv(loc.drop, drop);
      gl.uniform1fv(loc.stretch, stretch);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }

    function loop(ms) {
      draw(ms);
      frame = visible && !still.matches ? requestAnimationFrame(loop) : 0;
    }
    function play() { if (!frame && visible && !still.matches) frame = requestAnimationFrame(loop); }

    addEventListener('resize', resize);
    new IntersectionObserver(([e]) => { visible = e.isIntersecting; play(); }).observe(canvas);
    still.addEventListener('change', () => (still.matches ? draw(4200) : play()));
    resize();
    draw(4200);
    play();
  }

  document.querySelectorAll('canvas[data-drips]').forEach(start);

  // copy buttons, on both pages
  document.addEventListener('click', async (e) => {
    const b = e.target.closest('button[data-copy]');
    if (!b) return;
    const text = document.getElementById(b.dataset.copy).textContent;
    try { await navigator.clipboard.writeText(text); b.textContent = 'Copied'; }
    catch { getSelection().selectAllChildren(document.getElementById(b.dataset.copy)); b.textContent = 'Press Ctrl+C'; }
    setTimeout(() => (b.textContent = 'Copy'), 1600);
  });
})();
