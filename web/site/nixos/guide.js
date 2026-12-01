const russian = {
  skip: 'Перейти к инструкции',
  language: 'Язык',
  title: 'Установка erlu на NixOS',
  intro: 'Рецепт собирает erlu v0.1.3 из исходников вместе с тремя встроенными WASM-плагинами. Сборка проверена с Rust 1.99 из nixpkgs.',
  download: 'Скачать erlu.nix',
  tryTitle: 'Сборка и запуск',
  tryText: 'Сохраните erlu.nix и выполните команды из каталога с этим файлом.',
  systemTitle: 'Установка в систему',
  systemText: 'Положите erlu.nix рядом с configuration.nix и добавьте эту строку в существующий список environment.systemPackages.',
  applyText: 'Примените конфигурацию.',
  flakeText: 'Если флейк хранится в Git, добавьте erlu.nix через git add. Выполните команду из каталога флейка и замените my-host на имя вашей конфигурации.',
  launchText: 'Откройте erlu через меню приложений или выполните erlu в терминале.',
  updateTitle: 'Обновление erlu',
  updateText: 'Укажите в URL архива тег нового релиза и вычислите хеш распакованного архива. В примере замените v0.1.3 на новый тег.',
  hashText: 'Подставьте полученный хеш в sha256 в файле erlu.nix и пересоберите пакет или систему.',
};

const requested = new URLSearchParams(location.search).get('lang') ?? navigator.language;
const language = requested.toLowerCase().split('-')[0];
const isRussian = language === 'ru';
const displayLanguage = isRussian ? 'ru' : 'en';
const homeUrl = new URL('../', location.href);
homeUrl.searchParams.set('lang', language);
document.getElementById('home').href = homeUrl.href;
document.querySelector(`[hreflang="${displayLanguage}"]`).setAttribute('aria-current', 'page');

if (isRussian) {
  document.documentElement.lang = 'ru';
  document.title = `${russian.title} · erlu`;
  for (const node of document.querySelectorAll('[data-text]')) {
    node.textContent = russian[node.dataset.text];
  }
  document.querySelector('[data-text-aria]').setAttribute('aria-label', russian.language);
}

if (navigator.clipboard?.writeText) {
  const status = document.getElementById('copy-status');
  for (const code of document.querySelectorAll('pre > code')) {
    const button = document.createElement('button');
    const label = isRussian ? 'Копировать' : 'Copy';
    button.type = 'button';
    button.className = 'button secondary';
    button.textContent = label;
    button.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(code.textContent);
        status.textContent = isRussian ? 'Скопировано' : 'Copied';
        button.textContent = status.textContent;
      } catch {
        status.textContent = isRussian ? 'Выделите и скопируйте текст вручную' : 'Select and copy the text manually';
        button.textContent = status.textContent;
      }
    });
    code.after(button);
  }
}
