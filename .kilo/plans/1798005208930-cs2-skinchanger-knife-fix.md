# План: применить скины/модели ножей в CS2 (external Rust)

## Цель
Сделать так, чтобы выбранный скин (в первую очередь нож: Butterfly Crimson Web и др., def 515 / paint kit 12) реально применился и отрисовался в игре, а не только записался в поля. Сейчас код пишет fallback-поля и атрибуты, но не вызывает клиентскую регенерацию/смену модели, поэтому 3D-модель и материал не меняются (для ножа def 42/59 → 515 особенно заметно).

## Контекст и подтверждённое состояние
- Проект: `cs2-external-esp-rust`, внешний (external) оверлей, ветка `kilo/atomic-cove-5y5`, HEAD `a1e6ebd`. 22 изменённых + 5 новых файлов не закоммичены.
- `src/core/engine/skinchanger.rs` (текущий):
  - `tick` ~60 Гц, обход `m_hMyWeapons` (читает длину как `u64`, хотя оффсет объявлен `u32` — баг);
  - `apply_weapon`: сброс `m_bInitialized`/`m_bRestoreCustomMaterialAfterPrecache`, запись fallback-полей (`m_nFallback*`), faux `m_iItemID/-1`, account id, quality; `write_attributes` (Paint 6 / Pattern 7 / Wear 8) + `apply_mesh_mask`;
  - НЕ вызывает `RegenerateWeaponSkin`/`ApplyEconCustomization`/`SetModel`/`OnSubclassIDChanged`; нет remote-call/shellcode;
  - `attribute_buffers: HashMap<usize, usize>` — буферы `VirtualAllocEx` никогда не освобождаются (`Process::free` не вызывается нигде) → утечка VAD;
  - мёртвое поле `knife_original` (clippy `dead_code`);
  - жёсткие оффсеты атрибута: size `0x48`, def `0x30`, value `0x34`, init `0x38`; вектор атрибутов пишется только 2 qword (size + ptr), без `m_alloc` поля CUtlVector.
- `src/core/memory/mod.rs`: есть `alloc` (`VirtualAllocEx`) и `free` (`VirtualFreeEx`), но `free` не вызывается; нет `CreateRemoteThread`/`VirtualProtect`/shellcode.
- `src/core/offsets/mod.rs`: оффсеты `econ`/`pawn`/`bone` есть; нет `m_bDisallowSOC`, `m_bAttributesInitialized`, `m_szCustomName`, `m_bInitializedTags`, composite-owner `+0x610`.
- Билд/анализ (из аудита): `cargo check` pass (1 warning), `cargo test` 44/44 pass, но `cargo clippy --all-targets -- -D warnings` FAIL (4 ошибки): `dead_code` (`skinchanger.rs:57`), `derivable_impls` (`config/mod.rs:542`), `question_mark` (`player.rs:194`), `too_many_arguments` (`skinchanger.rs:262`). CI (`.github/workflows/auto_build.yml:34`) использует `-D warnings` → текущий код не пройдёт CI. MSRV в `Cargo.toml` = 1.81, фактически нужно ≥ 1.88. Нет `.gitattributes`. 5 новых модулей не закоммичены.

## Референсы (изучены)
- `referencs/Гитхаб проекты/botox-cs2-1.4/core/features/skins/skins.cpp` — эталон современной логики (in-process + hooks). Ключевое:
  - Резолв функций по сигнатурам: `SetModel`, `ApplyEconCustomization`, `RegenerateWeaponSkin`, `CreateWeaponComposite`, `ItemHasCustomVisuals`, `SetMeshGroupMask`, `SetBodyGroup`, `RebuildSecondarySkeletons`; tier0 `MemAlloc_AllocFunc/FreeFunc`, `_MakeGlobalSymbol`; `resourcesystem.dll ResourceSystem013`.
  - Константы: `k_attr_size=0x48`, composite-owner `ent+0x610`, `k_faux_id=0xF000000000000000`, mesh groups `hd=1`/`legacy=2`, ножи `41/42/59/500..526`, перчатки `4725/5027..5035`.
  - Последовательность apply (`apply_item`): собрать атрибуты `[6 kit, 7 seed, 8 wear, 80/81 stattrak, 113+s*4 stickers]`; выставить def_index, quality (3 нож / 9 stattrak / backup), `item_id = k_faux_id|handle` (+high/low, account id), `m_bRestoreCustomMaterialAfterPrecache=true`, `m_bInitialized=true`, `m_bInitializedTags=false`, `m_bAttributesInitialized=true`, XUID=0, fallback-поля, custom name; **подменить** `CAttributeList::m_Attributes` (UTL: size/pad/mem/alloc) и освободить старый; set mesh mask; `SetModel` (если изменилась модель); затем с `m_bDisallowSOC=false`: `ApplyEconCustomization(weapon,true)` → `RegenerateWeaponSkin(weapon+0x610,true)` → `CreateWeaponComposite(weapon,item,false,has_custom(item),nullptr)` → `RegenerateWeaponSkin(hud+0x610,true)`. `m_bDisallowSOC` врёт, т.к. `ApplyEconCustomization`/`RegenerateWeaponSkin` читают `GetSOCData` без null-check.
  - Backup/restore на предмет, drift reapply ограничен (3 бурста), hook на `FRAME_NET_UPDATE_POSTDATAUPDATE_END` (stage 7).
  - Продвинутое (анимация ножа): перепривязка skeleton-list `CModel +0x440/0x448` (записи 0x50) на anim-скелет ножа + `RebuildSecondarySkeletons` — для корректных клипов рук/анимации.
- `referencs/CS2Menu/src/skins.cpp` — меню/превью скинов (менее критично для логики).
- `referencs/velocity v2 .../menu.skins.cpp` — в основном UI (карточки скинов).

## Решения и допущения (рекомендации)
1. **Архитектура**: сохраняем внешний подход (без инъекции DLL). Регенерацию вызываем из внешнего процесса через `CreateRemoteThread` + shellcode-stub, резолвя адреса клиента по сигнатурам botox. Если в игре remote-вызов окажется ненадёжным — резервный путь: только чистые записи + флаг, и/или отдельный in-process режим (как botox) как fallback, но **не в scope** без отдельного решения.
2. **Область**: сначала корректно применить любой скин (paint/seed/wear, при наличии — StatTrak/стикеры) и сменить модель ножа/перчатки. Полноценный UI/превью — не в scope.
3. **Валидация**: автоматика (build/test/clippy/unit-тесты) + ручная проверка в игре пользователем (лог + визуально + без краша + без утечки + revert). Полный прогон в CS2 здесь невозможен.

## Данные/поток (как должно быть)
`tick` → список оружий (u32 длина) → для каждого: прочитать def → выбрать скин → собрать атрибуты → записать item-поля (faux id, account, SOC-off, initialized-флаги, XUID=0, fallback, quality, def для ножа) → подменить вектор атрибутов (size/pad/mem/alloc) → mesh mask → (опц.) `SetModel` → с `m_bDisallowSOC=false` вызвать регенерацию → лог/ошибки → на изменении/отключении освободить буфер и откатить.

## Порядок работ (задачи)
1. **Фаза 0 — подготовка**: подтвердить билд `client.dll` 17.12.2026; резолвить по сигнатурам botox `ApplyEconCustomization`, `RegenerateWeaponSkin` (singular, +0x610), `CreateWeaponComposite`, `ItemHasCustomVisuals`, `SetModel`, `SetMeshGroupMask`, `SetBodyGroup` (и опц. `RebuildSecondarySkeletons`); требовать уникальности (1 совпадение); кэшировать на билд. Использовать существующий сканер (`offsets/pattern.rs`, `offsets/dumper.rs`).
2. **Фаза 1 — чистые записи (без remote-вызовов)**:
   - `m_hMyWeapons`: читать `u32` (не `u64`).
   - `write_attributes`: писать полный CUtlVector (`size@0`, `pad@4`, `mem@8`, `alloc@0x10`); корректный `CEconItemAttribute` `0x48` (vtable@0, owner@8 → 0 или account, def@0x30, value@0x34, init@0x38); добавить StatTrak (80/81) и стикеры (113+), если есть в конфиге.
   - Добавить item-поля: `m_bDisallowSOC`, `m_bAttributesInitialized`, `m_szCustomName`, `m_bInitializedTags`; выставить faux id `0xF000000000000000|handle`, account id, XUID=0, quality (3/9/backup), fallback, def для ножа.
   - Нож: маппинг def 500..526 (и 41/42/59) → vmdl path + class; set def_index; mesh mask.
   - Убрать мёртвый `knife_original`; исправить `too_many_arguments`/`derivable_impls`/`question_mark` (clippy `-D warnings`).
3. **Фаза 2 — регенерация извне**:
   - Реализовать safe remote-call: `VirtualAllocEx` stub (`mov rcx/rdx, args; call func; ret`), `CreateRemoteThread`, `WaitForSingleObject`, проверка exit code, `VirtualFreeEx`; обработка ошибок и логирование; вызывать по флагу `regen_remote_call`, не каждый тик (по изменению/с ограничением частоты).
   - Последовательность на предмет (с `m_bDisallowSOC=false`): `ApplyEconCustomization(weapon,true)` → `RegenerateWeaponSkin(weapon+0x610,true)` → `CreateWeaponComposite(weapon,item,false,has_custom(item),nullptr)` → опц. `RegenerateWeaponSkin(hud+0x610,true)`.
   - Оценка риска: thread-affinity/состояние игры; античит-чувствительность; падение при неверных аргументах → логировать и откат на «только записи».
4. **Фаза 3 — модель ножа**: `SetModel` на world/hud entity + mesh mask + регенерация; опц. `OnSubclassIDChanged`/skeleton rebind (экспериментально, для клипов рук).
5. **Фаза 4 — утечки/надёжность**: освобождать `attribute_buffers` (RAII/явно на clear/disable/shutdown); убрать утечку `VirtualAllocEx`; добавить `.gitattributes`; поднять/пиновать MSRV (1.88 или пин зависимостей).
6. **Фаза 5 — валидация**: `cargo check/test/clippy -D warnings`; unit-тесты: билд атрибутов (layout, 3 + stattrak + stickers), запись UTL (size/pad/mem/alloc), маппинг ножей, round-trip stub; ручная проверка в игре (лог, визуал, краш, VAD/утечка, revert).

## Затронутые файлы
- `src/core/engine/skinchanger.rs` (основное: записи, атрибуты, утечки, ножи, вызов регенерации)
- `src/core/memory/mod.rs` (remote-call/stub, освобождение)
- `src/core/offsets/mod.rs` (новые оффсеты: disallow SOC, attributesInitialized, customName, initializedTags, compositeOwner 0x610)
- `src/core/offsets/dumper.rs` / `pattern.rs` (резолв функций по сигнатурам, если ещё нет)
- `Cargo.toml`/`.gitattributes` (MSRV/эOL) — при необходимости

## Риски
- Offset-старшинство после апдейта CS2; layout `CEconItemAttribute`/UTL мог измениться → резолв по schema/сигнатурам + проверка на старте.
- Remote-вызов клиентских функций из внешнего потока может быть ненадёжным/античит-чувствительным → флаг, fallback, валидация.
- `k_faux_id`/`m_bDisallowSOC` взаимодействие с SOC/инвентарём → тестировать на разных скинах.
- Модель ножа должна быть precache-находима; `SetModel` сбрасывает коллизию (botox это обходит) → при необходимости восстановить `m_Collision`.

## Вне scope (отдельные баги аудита, если нужно)
- `m_bSpottedByMask` читается как `bool` вместо `u32` (`player.rs:183`).
- `updater`: мёртвый `confirm_if_risky`, неочищенный `Status.notice`.
- `dumper.rs`: перекрытие чанков 1 MiB; memory: TOCTOU/права, `read_cstr` по границе страницы; `runtime`: гонка shutdown; `W2S` NaN; `config`: лимиты/map размеры; clippy/MSRV/.gitattributes (частично в фазе 4).

## Открытые вопросы (с рекомендациями)
1. Остаёмся внешним с remote-вызовом регенерации (рекомендую, совместимо с текущей архитектурой) или добавить опциональный in-process режим по образцу botox как fallback? — рекомендация: внешний + флаг + fallback «только записи», in-process только если remote-вызов не сработает в игре.
2. Область: только ножи/модели или все скины (включая StatTrak/стикеры в данных)? — рекомендация: сначала все базовые (paint/seed/wear) + нож, остальное по мере готовности.
3. Критерий приёмки в игре: модель ножа меняется, материал показывает скин, без краша/утечки, revert работает. — рекомендация: принять именно это.
