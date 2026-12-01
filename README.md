# 🕹️ CS2 External ESP | Rust Fork

Некоммерческий open-source форк [IMXNOOBX/cs2-external-esp](https://github.com/IMXNOOBX/cs2-external-esp), полностью переписанный с C++ на **Rust**.

## ✨ Основные изменения в Rust-форке

- **Нативный стек Windows:** Win32-оверлей + собственный DirectX 11 бэкенд (`windows` crate) + `egui`.
- **Оптимизация и анимации:** lock-free публикация состояния (`ArcSwap<Snapshot>`), нулевые аллокации строк в горячем цикле (`ArrayString`), плавные анимации меню, вкладок, смены тем и полосок HP/брони.
- **Встроенные темы:** 4 готовые цветовые схемы (`Default`, `Midnight`, `Light`, `Matrix`), выбираемые во вкладке **Settings** и сохраняемые в `config.json`.
- **Обратно совместимый `config.json`:** поддержка существующего формата настроек (секции `esp`, `world`, `utils`).
- **Удалён скриптинг (Solis):** проект сфокусирован на максимальной скорости, простоте и безопасности (read-only).

> [!IMPORTANT]
> Игра должна быть запущена в режиме **Windowed** или **Fullscreen Windowed** (Borderless).
> Запускайте `cs2-external-esp.exe` от имени администратора.

## 🛠️ Сборка из исходников (Windows)

Требуется установленный [Rust](https://rustup.rs/) (MSVC toolchain `x86_64-pc-windows-msvc`):

```sh
cargo test --lib
cargo build --release --target x86_64-pc-windows-msvc
```

Готовый `.exe` будет находиться в `target/x86_64-pc-windows-msvc/release/cs2-external-esp.exe`.

### Кросс-компиляция с Linux (опционально)

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

## 🎮 Управление

- `Insert` или `Right Shift` — открыть/закрыть меню (с сохранением `config.json`)
- `End` — сохранить настройки и выйти

## 💡 Дисклеймер

Проект предоставляется «как есть» исключительно в учебных целях. Использование стороннего ПО на защищённых серверах (VAC) осуществляется на ваш собственный риск.

## 💫 Благодарности и атрибуция

- Оригинальный проект и архитектура C++: [**IMXNOOBX**](https://github.com/IMXNOOBX/cs2-external-esp) и контрибьюторы.
- Дамп оффсетов CS2: [**a2x/cs2-dumper**](https://github.com/a2x/cs2-dumper).

## 🔖 Лицензия (CC BY-NC 4.0)

Проект распространяется под оригинальной лицензией [**Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**](LICENSE).

- **Разрешено:** копировать, распространять и перерабатывать (создавать форки) с обязательным указанием авторства оригинального автора и ссылкой на [оригинальный репозиторий](https://github.com/IMXNOOBX/cs2-external-esp).
- **Запрещено:** любое коммерческое использование и продажа оригинального или модифицированного кода/сборок.
