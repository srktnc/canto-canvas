for (const block of document.querySelectorAll('pre')) {
  const code = block.querySelector('code');
  const copy = document.createElement('button');
  copy.type = 'button';
  copy.textContent = 'Copy';
  copy.setAttribute('aria-live', 'polite');
  block.classList.add('copyable');
  block.append(copy);
  copy.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(code.textContent);
      copy.textContent = 'Copied';
    } catch {
      // Sandboxed local documents may lack clipboard access.
      const selection = window.getSelection();
      selection.selectAllChildren(code);
      copy.textContent = 'Selected';
    }
    setTimeout(() => { copy.textContent = 'Copy'; }, 2000);
  });
}

const mode = document.querySelector('.mode');
const screenImage = document.querySelector('.screen img');
function display(button) {
  const dark = document.documentElement.classList.contains('dark');
  const file = dark && button.dataset.image === 'planner.png' ? 'planner-dark.png' : button.dataset.image;
  screenImage.src = file;
  screenImage.alt = button.dataset.desc;
  screenImage.parentElement.href = file;
}
function select(button) {
  for (const item of button.parentElement.querySelectorAll('button')) {
    item.setAttribute('aria-pressed', String(item === button));
  }
}
mode.addEventListener('click', () => {
  const dark = document.documentElement.classList.toggle('dark');
  mode.setAttribute('aria-pressed', String(dark));
  mode.setAttribute('aria-label', dark ? 'Use light theme' : 'Use dark theme');
  display(document.querySelector('.picker [aria-pressed=true]'));
});
for (const button of document.querySelectorAll('.picker button')) {
  button.addEventListener('click', () => { select(button); display(button); });
}
for (const button of document.querySelectorAll('.filters button')) {
  button.addEventListener('click', () => {
    select(button);
    for (const article of document.querySelectorAll('article[data-kind]')) {
      article.hidden = button.dataset.category !== 'all' && article.dataset.kind !== button.dataset.category;
    }
  });
}
