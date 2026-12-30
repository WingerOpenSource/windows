<p align="center">
  <img src="wingerdash.jpg" alt="Winger Dash" width="200" style="border-radius: 28px;">
</p>

<h1 align="center">Winger Dash Launcher</h1>

<p align="center">
  Официальный лаунчер для Windows в стиле <b>Material Expressive 3</b>: тёмная тема, плавные анимации, установка игры в один клик.
</p>

<p align="center">
  <a href="https://github.com/WingerOpenSource/windows/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/WingerOpenSource/windows?style=for-the-badge&label=release&color=5CDDB4"></a>
  <a href="https://github.com/WingerOpenSource/windows/actions/workflows/build.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/WingerOpenSource/windows/build.yml?style=for-the-badge&label=build"></a>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/github/license/WingerOpenSource/windows?style=for-the-badge&color=5CDDB4"></a>
  <a href="https://dsc.gg/wdps"><img alt="Discord" src="https://img.shields.io/badge/Discord-dsc.gg%2Fwdps-5865F2?style=for-the-badge&logo=discord&logoColor=white"></a>
</p>

<p align="center">
  <a href="https://github.com/WingerOpenSource/windows/releases/latest"><b>Скачать установщик</b></a>
  &nbsp;·&nbsp;
  <a href="https://dsc.gg/wdps"><b>Discord-сервер</b></a>
  &nbsp;·&nbsp;
  <a href="https://drive.google.com/file/d/1N-1G2tTZF7wUQYUYJTP9hybLNN_QsaTn/view?usp=drive_link"><b>Архив игры</b></a>
</p>

---

## Возможности

| | |
|---|---|
| **Кнопка состояния игры** | Справа снизу — одна кнопка, которая сама меняет цвет и действие |
| **Выбор диска** | При установке можно выбрать любой локальный диск (C:\, D:\ и другие) |
| **Проверка обновлений** | По центру — версия лаунчера и кнопка проверки обновлений в GitHub Releases |
| **Флаги запуска** | `-noboarder` и `-fixwindow` включаются переключателями в настройках |
| **Переустановка на другой диск** | Переносит игру; если перенести не удалось — удаляет старую копию и скачивает заново |
| **Удаление игры** | Одна кнопка в настройках полностью удаляет файлы игры |
| **Автозапуск игры** | После установки архив распаковывается, находится `Winger Dash.exe` и игра запускается автоматически |
| **Установщик** | Отдельный `WingerDashSetup.exe` с пошаговой установкой и плавными переходами |

### Кнопка состояния

| Цвет | Надпись | Когда показывается | Действие |
|:---:|---|---|---|
| Синяя | **Установить** | Игра ещё не скачана | Открывает выбор диска и устанавливает игру |
| Жёлтая | **Остановить** | Игра скачивается / распаковывается / переносится | Останавливает загрузку и убирает недокачанное |
| Зелёная | **Играть** | Игра установлена, но не запущена | Запускает `Winger Dash.exe` с выбранными флагами |
| Красная | **Остановить** | Игра запущена | Закрывает игру |

Рядом с кнопкой во время загрузки показываются этап, процент, объём и скорость.

## Установка

1. Скачайте **`WingerDashSetup.exe`** со страницы [релизов](https://github.com/WingerOpenSource/windows/releases/latest).
2. Запустите установщик и пройдите шаги: приветствие → выбор папки → установка → готово.
3. Установщик создаст ярлыки в меню «Пуск» и на рабочем столе, а также запись в «Установка и удаление программ».

Можно обойтись и без установщика: скачайте `WingerDashLauncher.exe` и запустите — настройки сохранятся рядом с файлом (или в `%APPDATA%\WingerDash`).

## Настройки

Открываются кнопкой-шестерёнкой в правом верхнем углу.

### Флаги запуска

- **`-noborder`** *(в запросе также упоминается как `-noboarder`)* — запускать игру в окне без рамок на весь экран.
- **`-fixwindow`** — чинит окно игры: после Alt+Tab окно не уходит в угол и нормально разворачивается.

Флаги передаются игре в командной строке, а лаунчер дополнительно применяет их к окну `Winger Dash.exe`.

### Папка переустановки

Выберите другой диск и нажмите **«Переустановить»**:

1. Лаунчер попытается перенести файлы игры на новый диск.
2. Если перенести не удалось (`FAKE_DISC`) — старая копия удаляется, а игра загружается на новый диск заново.
3. По завершении на экране появится сообщение **«Игра переустановлена на диск X:\»** (или «Игра перемещена на диск X:\»).

### Удаление игры

Кнопка **«Удалить игру»** в настройках (с подтверждением). Удаляет папку игры с диска.

## Ошибки

| Код | Описание | Что делать |
|---|---|---|
| `IVALID_SERVER` | Не удалось связаться с сервером и установить игру | Проверить интернет, повторить установку |
| `FAKE_DISC` | Не удалось переместить файлы на диск | Проверить, что диск доступен для записи и на нём хватает места |
| `DEL_ERR` | Не удалось удалить игру | Закрыть игру и процессы, использующие файлы, и повторить |
| `CONNECT_ERR` | Не удалось связаться с localhost | Порт `127.0.0.1:47811` занят другим процессом — перезапустить лаунчер |

## Сборка из исходников

Проект — Cargo-workspace:

```
.
├─ launcher/      лаунчер (Rust + eframe/egui)
├─ Installer/     установщик (Rust + eframe/egui, встраивает exe лаунчера в payload/)
├─ ui-common/     общая тема Material Expressive 3, иконки и виджеты
└─ .github/workflows/build.yml   сборка и релиз через GitHub Actions
```

Все сборки выполняются в **GitHub Actions** на `windows-latest` (workflow `Build`):

- push в `main` — сборка и загрузка артефактов (`WingerDashLauncher.exe`, `WingerDashSetup.exe`);
- тег вида `v1.1` — дополнительно публикуется GitHub Release, в который вкладывается только установщик `WingerDashSetup.exe` (лаунчер уже встроен в него).

Локальная сборка (при необходимости):

```powershell
cargo build --release -p winger-dash-launcher
Copy-Item target/release/WingerDashLauncher.exe Installer/payload/WingerDashLauncher.exe -Force
cargo build --release -p wdps-installer
```

## Ссылки

- **Скачать игру:** https://drive.google.com/file/d/1N-1G2tTZF7wUQYUYJTP9hybLNN_QsaTn/view?usp=drive_link
- **Discord:** https://dsc.gg/wdps
- **Релизы:** https://github.com/WingerOpenSource/windows/releases
- **Исходники:** https://github.com/WingerOpenSource/windows

## История версий

- **v1.2** — исправлено создание ярлыков в установщике: ярлыки создаются нативно через COM (`IShellLinkW`), русские имена больше не ломаются; ярлык «Удалить Winger Dash» теперь корректно запускает удаление (`--uninstall`); исправлена расшифровка сообщений об ошибках.
- **v1.1** — исправлена кодировка русского текста в лаунчере и установщике; в релиз вкладывается только установщик.
- **v1.0** — первый релиз лаунчера и установщика.

## Лицензия

Проект распространяется по лицензии [GNU GPL v3](LICENSE).
