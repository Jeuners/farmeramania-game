// Farmeramania – Hauptseite: Status vom Server, Code prüfen, Warteliste. Keine externen Dienste.
(function () {
  'use strict';

  async function post(path, body) {
    const response = await fetch(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    let data = null;
    try { data = await response.json(); } catch (_) { /* leere oder keine JSON-Antwort */ }
    return { status: response.status, data: data };
  }

  function say(el, text, kind) {
    el.textContent = text;
    el.className = 'feedback' + (kind ? ' is-' + kind : '');
  }

  function problem(result) {
    const kind = result.data && result.data.error && result.data.error.kind;
    if (result.status === 429) return 'Zu viele Versuche. Bitte warte ein paar Minuten.';
    if (kind === 'BadRequest') return result.data.error.detail;
    if (kind === 'Full') return 'Die Liste ist im Moment voll. Schau später noch einmal vorbei.';
    return 'Das hat leider nicht geklappt. Bitte versuche es später noch einmal.';
  }

  async function guarded(button, task) {
    button.disabled = true;
    try { await task(); } catch (_) { return false; } finally { button.disabled = false; }
    return true;
  }

  // Status: gilt die Einladungspflicht noch?
  fetch('/v1/info').then(function (r) { return r.ok ? r.json() : null; }).then(function (info) {
    if (info && info.invite_only === false) {
      document.getElementById('status-text').textContent = 'Der Server ist gerade für alle offen.';
    }
  }).catch(function () { /* Standardtext bleibt */ });

  // Code prüfen
  const codeForm = document.getElementById('code-form');
  const codeInput = document.getElementById('code-input');
  const codeNote = document.getElementById('code-feedback');
  codeInput.addEventListener('input', function () { codeInput.value = codeInput.value.toUpperCase(); });
  codeForm.addEventListener('submit', async function (event) {
    event.preventDefault();
    const code = codeInput.value.trim();
    if (!code) { say(codeNote, 'Bitte gib deinen Code ein.', 'error'); return; }
    say(codeNote, 'Wird geprüft …', '');
    const ok = await guarded(codeForm.querySelector('button'), async function () {
      const result = await post('/v1/invite/check', { code: code });
      if (result.status === 200 && result.data) {
        say(codeNote, result.data.valid ? 'Dieser Code ist gültig. Trag ihn im Spiel unter „Online spielen“ ein.' : 'Dieser Code ist ungültig oder schon benutzt.', result.data.valid ? 'ok' : 'error');
      } else {
        say(codeNote, problem(result), 'error');
      }
    });
    if (!ok) say(codeNote, 'Keine Verbindung. Bitte versuche es später noch einmal.', 'error');
  });

  // Warteliste
  const listForm = document.getElementById('list-form');
  const listNote = document.getElementById('list-feedback');
  listForm.addEventListener('submit', async function (event) {
    event.preventDefault();
    const data = new FormData(listForm);
    const email = String(data.get('email') || '').trim();
    if (!email) { say(listNote, 'Bitte gib deine E-Mail-Adresse ein.', 'error'); return; }
    if (!data.get('consent')) { say(listNote, 'Bitte stimme dem Erhalt von Neuigkeiten zu.', 'error'); return; }
    say(listNote, 'Wird eingetragen …', '');
    const ok = await guarded(listForm.querySelector('button'), async function () {
      const result = await post('/v1/waitlist', { email: email, consent: true, website: String(data.get('website') || '') });
      if (result.status === 200) {
        listForm.reset();
        say(listNote, 'Fast geschafft: Wir schicken dir eine E-Mail mit einem Bestätigungslink. Erst nach der Bestätigung stehst du auf der Liste.', 'ok');
      } else {
        say(listNote, problem(result), 'error');
      }
    });
    if (!ok) say(listNote, 'Keine Verbindung. Bitte versuche es später noch einmal.', 'error');
  });
})();
