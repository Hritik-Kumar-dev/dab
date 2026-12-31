// The same arguments the app passes to ffmpeg (src/job.rs).
const CRF = { small: 32, balanced: 27, good: 22 };

function commands(o) {
  // These characters mean something to a shell even inside quotes.
  if (/["`$\r\n]/.test(o.file) || !o.file.trim()) return null;
  const file = o.file.startsWith('-') ? './' + o.file : o.file;
  const dot = file.lastIndexOf('.');
  const slash = Math.max(file.lastIndexOf('/'), file.lastIndexOf('\\'));
  const stem = dot > slash + 1 ? file.slice(0, dot) : file;
  const ext = dot > slash + 1 ? file.slice(dot + 1) : 'mp4';
  const q = (s) => `"${s}"`;
  const out = (suffix, e) => q(`${stem.replace(/%/g, '_')}-${suffix}.${e}`);
  const start = Math.max(0, Number(o.start) || 0);
  const length = Math.max(1, Number(o.length) || 1);
  const i = `-i ${q(file)}`;
  let ff, dab = `dab ${o.job} ${q(file)}`;
  switch (o.job) {
    case 'compress': {
      const scale = o.height === '0' ? 'scale=trunc(iw/2)*2:trunc(ih/2)*2' : `scale=-2:${o.height}`;
      ff = `${i} -vf "${scale}" -c:v libx264 -crf ${CRF[o.quality]} -pix_fmt yuv420p -c:a aac -b:a 128k -movflags +faststart ${out('small', 'mp4')}`;
      dab += (o.height === '0' ? '' : ` --height ${o.height}`) + ` --quality ${o.quality}`;
      break;
    }
    case 'trim':
      ff = `-ss ${start} ${i} -t ${length} -c copy ${out('clip', ext)}`;
      dab += ` --start ${start} --end ${start + length}`;
      break;
    case 'audio': ff = `${i} -vn -c:a copy ${out('audio', 'm4a')}`; break;
    case 'mp3': ff = `${i} -vn -b:a 192k ${out('audio', 'mp3')}`; break;
    case 'wav': ff = `${i} -vn ${out('audio', 'wav')}`; break;
    case 'convert':
      ff = `${i} -c copy ${out('converted', o.to)}`;
      dab += ` --to ${o.to}`;
      break;
    case 'gif':
      ff = `-ss ${start} -t ${length} ${i} -vf "fps=12,scale=min(480\\,iw):-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse" ${out('anim', 'gif')}`;
      dab += ` --start ${start} --end ${start + length}`;
      break;
    case 'thumb':
      ff = `-ss ${start} ${i} -frames:v 1 -q:v 2 ${out('frame', 'jpg')}`;
      dab += ` --start ${start}`;
      break;
  }
  return { ffmpeg: `ffmpeg -n ${ff}`, dab };
}

if (typeof document !== 'undefined' && document.getElementById('jobs')) {
  const jobs = [['compress', 'Make smaller'], ['trim', 'Cut a clip'], ['audio', 'Get audio'], ['mp3', 'Get MP3'], ['wav', 'Get WAV'], ['convert', 'Change format'], ['gif', 'Make GIF'], ['thumb', 'Save a frame']];
  const state = { job: 'compress', height: '720', quality: 'balanced', to: 'mp4' };
  const $ = (id) => document.getElementById(id);
  const press = (box, b) => box.querySelectorAll('button').forEach((x) => x.setAttribute('aria-pressed', x === b));

  function render() {
    document.querySelectorAll('[data-for]').forEach((el) => (el.hidden = !el.dataset.for.split(' ').includes(state.job)));
    const c = commands({ ...state, file: $('file').value, start: $('start').value, length: $('length').value });
    $('ff').textContent = c ? c.ffmpeg : 'Type a file name without quotes, $ or backticks.';
    $('dab').textContent = c ? c.dab : '';
    $('hint').textContent = state.job === 'audio' ? 'Most MP4 files carry AAC sound, which this saves as .m4a. For other sound, use Get MP3.' : '';
  }

  for (const [id, name] of jobs) {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = name;
    b.setAttribute('aria-pressed', id === state.job);
    b.onclick = () => { state.job = id; press($('jobs'), b); render(); };
    $('jobs').appendChild(b);
  }
  document.querySelectorAll('[data-set]').forEach((box) => box.querySelectorAll('button').forEach((b) =>
    (b.onclick = () => { state[box.dataset.set] = b.dataset.v; press(box, b); render(); })));
  ['file', 'start', 'length'].forEach((id) => $(id).addEventListener('input', render));
  render();
} else if (typeof module !== 'undefined') {
  module.exports = commands;
}
