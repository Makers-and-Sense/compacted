// The local editor. Every change is kept on this computer and shown in the preview; the only
// request that leaves the computer is Send, made by `compacted` itself.
(() => {
  const data = JSON.parse(document.getElementById('editor-data').textContent);
  const root = location.pathname.replace(/\/$/, '');
  const form = document.querySelector('.side'), frame = document.querySelector('.preview');
  const status = form.querySelector('.status');
  const edits = Object.assign({ intro: '', hidden: [] }, data.edits);
  const call = (method, path, body) => fetch(root + path, {
    method, body, headers: { 'content-type': 'application/json', 'x-compacted': '1' },
  });

  const intro = form.querySelector('[name=intro]'), count = form.querySelector('[data-for=intro]');
  intro.maxLength = data.max;
  intro.value = edits.intro;
  const counted = () => { count.textContent = `${intro.value.length} / ${data.max}`; };
  counted();

  // Checked means left out: that part is removed before the preview and before sending.
  const list = form.querySelector('.parts');
  for (const p of data.parts) {
    const li = document.createElement('li');
    const label = document.createElement('label');
    const box = document.createElement('input');
    box.type = 'checkbox'; box.name = p.name; box.checked = edits.hidden.includes(p.name);
    const text = document.createElement('span');
    text.innerHTML = '<b></b><small></small>';
    text.querySelector('b').textContent = p.name;
    text.querySelector('small').textContent = p.about;
    box.onchange = () => {
      edits.hidden = edits.hidden.filter(k => k !== p.name);
      if (box.checked) edits.hidden.push(p.name);
      li.classList.toggle('off', box.checked);
      save();
    };
    li.classList.toggle('off', box.checked);
    label.append(box, text);
    li.append(label);
    list.append(li);
  }

  let timer;
  function save() {
    status.textContent = 'Saving…';
    clearTimeout(timer);
    timer = setTimeout(flush, 400);
  }
  async function flush() {
    clearTimeout(timer);
    const r = await call('PUT', '/edits', JSON.stringify(edits));
    if (!r.ok) { status.textContent = await r.text(); return false; }
    status.textContent = 'Saved on this computer';
    frame.src = `${root}/preview?${Date.now()}`;
    return true;
  }
  intro.oninput = () => { edits.intro = intro.value; counted(); save(); };

  const confirmBox = form.querySelector('.confirm'), actions = form.querySelector('.actions');
  form.querySelector('[data-do=send]').onclick = async () => {
    if (!(await flush())) return;
    const r = await call('POST', '/summary');
    const out = await r.json();
    confirmBox.querySelector('.where').textContent = out.site.replace(/^https?:\/\//, '');
    const ul = confirmBox.querySelector('.sendlist');
    ul.replaceChildren(...out.sent.map(t => Object.assign(document.createElement('li'), { textContent: t })));
    confirmBox.hidden = false; actions.hidden = true;
    confirmBox.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
  };
  form.querySelector('[data-do=back]').onclick = () => { confirmBox.hidden = true; actions.hidden = false; };
  const done = (html) => {
    confirmBox.hidden = true; actions.hidden = true;
    const box = form.querySelector('.done');
    box.hidden = false; box.innerHTML = html;
  };
  form.querySelector('[data-do=really-send]').onclick = async e => {
    e.target.disabled = true; e.target.textContent = 'Sending…';
    const r = await call('POST', '/send');
    if (!r.ok) {
      e.target.disabled = false; e.target.textContent = 'Send';
      status.textContent = await r.text();
      confirmBox.hidden = true; actions.hidden = false;
      return;
    }
    const { url } = await r.json();
    done('<h2>Sent as a private draft</h2><p class="hint">Sign in with GitHub there and press Publish. Nothing is public until you do.</p><p><a class="btn" href="" rel="noopener">Sign in and publish</a></p>');
    const a = form.querySelector('.done a');
    a.href = url;
    location.href = url;
  };
  form.querySelector('[data-do=close]').onclick = async () => {
    await flush();
    await call('POST', '/close');
    done('<h2>Closed</h2><p class="hint">Nothing was sent. Your choices are saved next to your page for next time. You can close this tab.</p>');
  };

})();
