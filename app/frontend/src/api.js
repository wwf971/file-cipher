// The apis of the core, called by their names (doc/fcph_impl.md#the-apis), and what the page asks of
// the window it is in (shell/*: files shown in their folder, put on and read from the clipboard;
// files and folders chosen; what the window tells it: files dropped).
//
// In the window (Tauri) an api goes through one command of the window, api_call. In a browser (the
// page developed, or looked at by a test) it goes over http to `fcph serve`
// (?backend=http://127.0.0.1:45450), and what only the window does is said not to be there.
const tauri = typeof window !== 'undefined' && window.__TAURI_INTERNALS__ ? window.__TAURI_INTERNALS__ : null;
export const isWindow = Boolean(tauri);
const backend = new URLSearchParams(typeof window !== 'undefined' ? window.location.search : '').get('backend') ?? 'http://127.0.0.1:45450';

// what an api refused: its message, and the code of the refusal
export class ApiError extends Error {
  constructor(message, code) {
    super(message);
    this.code = code;
  }
}

function answerData(name, answer) {
  if (!answer || answer.code !== 0) throw new ApiError(answer?.message || `the api ${name} refused`, answer?.code ?? -5);
  return answer.data;
}

export async function call(name, param = {}) {
  if (tauri) return answerData(name, await tauri.invoke('api_call', { name, param }));
  // a page in a browser: what the window does itself is not there (a test stands one in: window.fcphShell)
  if (name.startsWith('shell/') || name === 'app/quit') {
    const standIn = typeof window !== 'undefined' ? window.fcphShell : null;
    if (standIn) return standIn(name, param);
    throw new ApiError('Only the window of the app does this.', -4);
  }
  const response = await fetch(`${backend}/api`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name, param }) });
  return answerData(name, await response.json());
}

// a text put on the system's clipboard
export async function textCopy(text) {
  if (tauri) {
    await call('shell/copyText', { text });
    return;
  }
  await navigator.clipboard.writeText(text);
}

// files or folders chosen through the system's dialog (in a browser: a path typed)
export async function pathPick({ title, isFolder = false } = {}) {
  if (!tauri) {
    const typed = window.prompt(title ?? 'Path', '');
    return typed && typed.trim() ? [typed.trim()] : [];
  }
  const { open } = await import('@tauri-apps/plugin-dialog');
  const picked = await open({ title, multiple: true, directory: isFolder, recursive: false });
  if (!picked) return [];
  return Array.isArray(picked) ? picked : [picked];
}

export async function folderPick({ title } = {}) {
  if (!tauri) {
    const typed = window.prompt(title ?? 'Folder', '');
    return typed && typed.trim() ? typed.trim() : null;
  }
  const { open } = await import('@tauri-apps/plugin-dialog');
  const picked = await open({ title, multiple: false, directory: true, recursive: false });
  return typeof picked === 'string' ? picked : null;
}

// what the window tells the page (fcph:drop, fcph:closeAsk); answers what stops the listening
export async function windowListen(name, tell) {
  // in a browser no window tells the page anything: the same events come as events of the page
  // (window.dispatchEvent(new CustomEvent('fcph:drop', { detail }))), for a stand-in and the tests
  if (!tauri) {
    const listener = (event) => tell(event.detail);
    window.addEventListener(name, listener);
    return () => window.removeEventListener(name, listener);
  }
  const { listen } = await import('@tauri-apps/api/event');
  return listen(name, (event) => tell(event.payload));
}
