# Contributing

Спасибо за интерес к улучшению **cs2-external-esp** (Rust fork).

## Принципы проекта

Это **read-only** внешний оверлей для обучения и анализа (только чтение памяти для визуализации ESP).

### Запрещено:
- Любой gameplay-assist (aimbot, triggerbot, recoil control, movement assistance и т.д.).
- Запись в память игры в runtime или обход античитов.
- Коммерческое использование (нарушает лицензию CC BY-NC 4.0).

## Требования к коду

Перед открытием Pull Request убедитесь, что проходят все проверки:

```sh
cargo fmt --check
cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo test --lib
```

Пожалуйста, сохраняйте атрибуцию оригинального автора **IMXNOOBX** и условия лицензии [LICENSE](LICENSE).
