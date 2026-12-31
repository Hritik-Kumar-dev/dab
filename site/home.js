// The videos, the chapter list that follows them, and the "what happens" diagram.
(() => {
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const pressed = (all, one, attr = 'aria-pressed', on = 'true') =>
    all.forEach((b) => (b === one ? b.setAttribute(attr, on) : b.setAttribute(attr, 'false')));

  // Videos play only while they can be seen.
  const stopped = new WeakSet();
  const watch = new IntersectionObserver((entries) => entries.forEach(({ target, isIntersecting }) => {
    if (isIntersecting && !still && !stopped.has(target)) target.play().catch(() => {});
    else target.pause();
  }), { threshold: 0.25 });
  document.querySelectorAll('video').forEach((v) => {
    if (still) v.controls = true;
    watch.observe(v);
  });

  // Start times come from scripts/record.py.
  const tours = {
    app: [[0, 'Drop your file', 'Drag it onto the window.'], [1.8, 'Pick the job', 'Here: make it smaller, at 480p.'],
      [5.33, 'Watch it work', 'A real progress bar, with Cancel.'], [6.83, 'Done', 'The new size, and a button to open it.']],
    tui: [[0, 'Drop your file', 'Dropping it on the terminal types its name.'], [2, 'Get the audio', 'Click the job, then Run. smear does it.'],
      [5.77, 'Make it smaller', 'Pick 480p. FFmpeg does it, with progress.']],
  };
  const demo = document.getElementById('demo'), list = document.getElementById('chapters'), pause = document.getElementById('pause');
  let tour = tours.app;

  function load(name) {
    tour = tours[name];
    list.replaceChildren(...tour.map(([at, title, text], i) => {
      const li = document.createElement('li'), b = document.createElement('button');
      const strong = document.createElement('strong');
      strong.textContent = title;
      b.type = 'button';
      b.append(strong, text, document.createElement('i'));
      b.onclick = () => { demo.currentTime = at + 0.01; stopped.delete(demo); demo.play().catch(() => {}); };
      li.append(b);
      return li;
    }));
    if (!demo.src.endsWith(`${name}.mp4`)) {
      demo.poster = `media/${name}.jpg`;
      demo.src = `media/${name}.mp4`;
      if (!still && !stopped.has(demo)) demo.play().catch(() => {});
    }
    const screen = document.getElementById('screen');
    screen.classList.toggle('app', name === 'app');
    screen.classList.toggle('dark', name === 'tui');
    follow();
  }

  function follow() {
    const t = demo.currentTime, end = demo.duration || tour[tour.length - 1][0] + 4;
    list.querySelectorAll('button').forEach((b, i) => {
      const from = tour[i][0], to = tour[i + 1] ? tour[i + 1][0] : end;
      const here = t >= from && t < to;
      if (here) b.setAttribute('aria-current', 'step'); else b.removeAttribute('aria-current');
      b.style.setProperty('--p', t >= to ? 1 : here ? (t - from) / (to - from) : 0);
    });
    pause.textContent = demo.paused ? 'Play' : 'Pause';
  }
  (function tick() { follow(); requestAnimationFrame(tick); })();
  pause.onclick = () => {
    if (demo.paused) { stopped.delete(demo); demo.play().catch(() => {}); }
    else { stopped.add(demo); demo.pause(); }
  };
  const tabs = document.querySelectorAll('[data-tab]');
  tabs.forEach((b) => (b.onclick = () => { pressed(tabs, b, 'aria-selected'); load(b.dataset.tab); }));
  load('app');

  // The diagram: which engine takes each job, and the command it is given.
  const copy = 'Nothing is re-encoded here, and smear is several times quicker at that.';
  const jobs = [['compress', 'Make smaller', 'ffmpeg', 'Encoding H.264 is faster in FFmpeg.'],
    ['trim', 'Cut a clip', 'smear', copy], ['audio', 'Get audio', 'smear', copy], ['convert', 'Change format', 'smear', copy],
    ['gif', 'Make GIF', 'ffmpeg', 'FFmpeg makes a smaller GIF, slightly faster.'],
    ['mp3', 'Get MP3', 'ffmpeg', 'smear hands MP3 to FFmpeg anyway, so dab goes straight there.'],
    ['thumb', 'Save a frame', 'smear', 'smear grabs a single frame about twice as fast.']];
  const box = document.getElementById('flowjobs');
  const $ = (id) => document.getElementById(id);
  function follow_job([id, , engine, why], button) {
    pressed(box.querySelectorAll('button'), button);
    for (const e of ['smear', 'ffmpeg']) {
      $(`lane-${e}`).classList.toggle('on', e === engine);
      $(`node-${e}`).classList.toggle('on', e === engine);
    }
    const c = commands({ job: id, file: 'video.mp4', start: 30, length: 10, height: '720', quality: 'balanced', to: 'mkv' });
    $('flowcmd').textContent = c.ffmpeg.replace(/^ffmpeg/, engine);
    $('newname').textContent = c.ffmpeg.match(/"([^"]+)"$/)[1];
    $('flowwhy').textContent = `${why}${engine === 'smear' ? ' Without smear installed, FFmpeg does it.' : ''}`;
  }
  jobs.forEach((job) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = job[1];
    b.onclick = () => follow_job(job, b);
    box.append(b);
  });
  follow_job(jobs[0], box.firstChild);
})();
