/* Three small enhancements, no libraries: copy buttons on command blocks, the group chips of the feature list, and the four install choices. */
/* The contact form: POST the fields as multipart FormData, say what happened in the page. Without this script the form posts normally. */
(function () {
  var f = document.getElementById('contact-form');
  if (!f) return;
  var st = document.getElementById('contact-status'), btn = f.querySelector('button[type=submit]');
  function say(text, cls) { st.textContent = text; st.className = 'cstat ' + cls; }
  f.addEventListener('submit', function (e) {
    if (!window.fetch || !window.FormData) return;
    e.preventDefault();
    if (!f.reportValidity()) return;
    var fd = new FormData(f), hp = f.getAttribute('data-honeypot');
    var topic = f.elements.topic; var label = topic.options[topic.selectedIndex].text;
    fd.set(f.getAttribute('data-subject'), 'SkyCtl site: ' + label);
    fd.set('topic_label', label);
    fd.delete('redirect'); fd.delete('_next');
    if (fd.get(hp)) { f.reset(); say('Thank you. Your message was sent.', 'ok'); return; } // a bot ticked the hidden box: pretend, send nothing
    btn.disabled = true; say('Sending…', 'wait');
    // multipart FormData, no Content-Type header of ours (the browser adds the boundary), as the service documents
    fetch(f.action, { method: 'POST', body: fd })
      .then(function (r) { return r.json().catch(function () { return {}; }).then(function (j) { return { ok: r.ok && j.success !== false, j: j }; }); })
      .then(function (res) {
        btn.disabled = false;
        if (res.ok) { f.reset(); say('Thank you. Your message was sent.', 'ok'); }
        else say('The message was not sent' + (res.j && res.j.message ? ': ' + res.j.message + '.' : '.') + ' Please try again later, or open a GitHub issue.', 'err');
      })
      .catch(function () { btn.disabled = false; say('The message was not sent: no connection to the form service. Please try again later, or open a GitHub issue.', 'err'); });
  });
})();
(function () {
  document.querySelectorAll('pre.cmd').forEach(function (pre) {
    if (!navigator.clipboard) return;
    var b = document.createElement('button');
    b.type = 'button'; b.className = 'cp'; b.textContent = 'Copy';
    b.setAttribute('aria-label', 'Copy these commands');
    b.addEventListener('click', function () {
      var code = pre.querySelector('code');
      navigator.clipboard.writeText((code || pre).innerText.replace(/\n$/, '')).then(function () {
        b.textContent = 'Copied'; setTimeout(function () { b.textContent = 'Copy'; }, 1800);
      });
    });
    pre.classList.add('has-cp'); pre.appendChild(b);
  });
  // The feature list: a group chip shows that group alone, "Everything" shows all. Without this script the chips are jump links.
  var chips = document.querySelectorAll('[data-only]');
  chips.forEach(function (c) {
    c.addEventListener('click', function (e) {
      e.preventDefault();
      var g = c.getAttribute('data-only');
      document.querySelectorAll('[data-group]').forEach(function (s) { s.hidden = !!g && s.getAttribute('data-group') !== g; });
      document.querySelectorAll('#apart,#coming').forEach(function (s) { s.hidden = !!g; });
      chips.forEach(function (o) { if (o === c) o.setAttribute('aria-current', 'true'); else o.removeAttribute('aria-current'); });
    });
  });
  if (chips.length && /^#(?!g-|apart|coming)./.test(location.hash)) { var t = document.getElementById(location.hash.slice(1)); if (t) t.scrollIntoView(); }
  var tabs = document.querySelectorAll('[data-tab]');
  if (!tabs.length) return;
  var names = Array.prototype.map.call(tabs, function (t) { return t.getAttribute('data-tab'); });
  function show(name) {
    document.querySelectorAll('[data-panel]').forEach(function (p) { p.hidden = p.getAttribute('data-panel') !== name; });
    tabs.forEach(function (t) {
      var on = t.getAttribute('data-tab') === name;
      if (on) t.setAttribute('aria-current', 'page'); else t.removeAttribute('aria-current');
    });
  }
  // The visitor's own system is only a first guess: an address with #pi, #linux, #macos or #windows wins.
  function guess() {
    var ua = navigator.userAgent;
    if (/Windows/.test(ua)) return 'windows';
    if (/Macintosh/.test(ua) && !(navigator.maxTouchPoints > 1)) return 'macos'; // an iPad also says Macintosh
    if (/Linux x86_64/.test(ua) && !/Android/.test(ua)) return 'linux';
    return 'pi'; // phones, tablets and everything else
  }
  function fromHash() {
    var n = location.hash.slice(1);
    return names.indexOf(n) >= 0 ? n : '';
  }
  tabs.forEach(function (t) {
    t.addEventListener('click', function (e) { e.preventDefault(); var n = t.getAttribute('data-tab'); show(n); history.replaceState(null, '', '#' + n); });
  });
  window.addEventListener('hashchange', function () { var n = fromHash(); if (n) show(n); });
  show(fromHash() || guess());
})();
