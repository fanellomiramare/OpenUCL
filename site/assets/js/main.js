const root = document.documentElement;
document.getElementById('theme').onclick = () => {
  const now = root.dataset.theme || (matchMedia('(prefers-color-scheme:dark)').matches ? 'dark' : 'light');
  root.dataset.theme = now === 'dark' ? 'light' : 'dark';
  try { localStorage.theme = root.dataset.theme } catch {}
};
for (const b of document.querySelectorAll('[data-copy]')) b.onclick = async () => {
  try { await navigator.clipboard.writeText(b.dataset.copy); b.textContent = 'Copied' }
  catch { getSelection().selectAllChildren(b.previousElementSibling); b.textContent = 'Selected' }
  setTimeout(() => b.textContent = 'Copy', 1800);
};
