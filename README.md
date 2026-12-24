# Natelefon (Android + PC)

Лёгкий клиент для автоматического поиска, многопоточной проверки и подключения к бесплатным VPN/прокси-конфигурациям с упором на обход DPI, замедления трафика и глушения — **для телефона (Android) и ПК (Windows)** на общем ядре **Rust**.

## На чём написано

- **Ядро (`rust_core/`) — 100% Rust** (`tokio`, `reqwest` + `rustls`, `serde`, `jni`): парсеры `VLESS/Reality`, `VMess`, `Trojan`, `Shadowsocks/SS-2022`, `Hysteria2`, `WireGuard/AWG`, дедупликация, асинхронный загрузчик подписок, TCP/UDP pre-check, пакетная E2E-проверка через `clash_api` (реальный HTTP 204), генератор конфигов `sing-box` v1.14, автомат обхода DPI и кэш.
- **ПК-клиент (`pc_app/`) — 100% Rust** (`natelefon-pc.exe`): использует то же ядро `natelefon_core`, запускает `sing-box.exe`, автоматически настраивает/восстанавливает системный прокси Windows (с исключением LAN) и открывает защищённую токеном локальную тёмную панель на `127.0.0.1`.
- **Android-оболочка (`android/`) — Kotlin + Jetpack Compose** (Material 3): UI, `VpnService`, раздельное туннелирование, уведомления и адаптивный watchdog.
- **Движки туннеля:** `sing-box` v1.14.11 (протоколы шифрования, Reality, Hysteria2, TLS-фрагментация, DoH/DoT) и `tun2proxy` v0.8.10 (**Rust** библиотека для проброса Android TUN → SOCKS5).

## Сборка под Android и Android TV (APK)

```powershell
.\build.ps1                  # мобильная версия (mobile): arm64-v8a, armeabi-v7a, x86_64, universal
.\build.ps1 -Flavor tv       # версия для Android TV / Google TV (Leanback + пульт D-pad)
.\build.ps1 -Flavor all      # собрать обе версии сразу
```

Артефакты появляются в:
- `android\app\build\outputs\apk\mobile\debug\` (`app-mobile-arm64-v8a-debug.apk` ~45 МБ и др.)
- `android\app\build\outputs\apk\tv\debug\` (`app-tv-arm64-v8a-debug.apk`, `app-tv-armeabi-v7a-debug.apk`, `app-tv-universal-debug.apk`)

**Особенности Android TV (`app.natelefon.vpn.tv`):**
- Поддержка `LEANBACK_LAUNCHER` и фирменного баннера `320×180` на главном экране TV.
- Видимая рамка фокуса для пульта (D-pad / OK / Back), автофокус на кнопке подключения и безопасные отступы overscan.
- Собираются отдельные APK под `arm64-v8a` (Shield, новые Google TV) и `armeabi-v7a` (Mi Box, недорогие TV-приставки).

Полезные флаги:
- `.\build.ps1 -Abis arm64-v8a` — собрать только под ARM64.
- `.\build.ps1 -SkipRust -SkipNativeDownload` — быстрая пересборка только Kotlin/UI.
- `.\build.ps1 -Release` — release-сборка.

## Сборка и запуск под ПК (Windows)

```powershell
.\build-pc.ps1
.\dist\pc\natelefon-pc.exe
```

Режимы CLI:
- `natelefon-pc.exe` — тёмная веб-панель управления на `127.0.0.1` с одноразовым токеном сессии.
- `natelefon-pc.exe scan` — 2-этапный поиск и реальная E2E-проверка (HTTP 204) нод.
- `natelefon-pc.exe connect [--mode auto|tls_fragment|reality_or_quic|max_bypass] [--no-system-proxy]` — автоподключение + watchdog.
- `natelefon-pc.exe proxy-off` — экстренно выключить системный прокси Windows.
- `natelefon-pc.exe check` — проверить наличие `sing-box.exe` и кэш.

## Безопасность и защита файлов от утечек

- Бесплатный VPN/прокси **не имеет доступа к локальным файлам** на телефоне или ПК — он передаёт только сетевой трафик.
- Весь **HTTPS/TLS-трафик** (банки, Telegram, Google, сайты) остаётся зашифрован от конца до конца между приложением и сервером назначения.
- Включена **«Строгая защита от утечек»** (по умолчанию ВКЛ и на телефоне, и на ПК):
  - Блокирует выход через прокси опасных портов обмена файлами, удалённого доступа и незашифрованных протоколов (`SMB 445`, `NetBIOS 137–139`, `RPC 135`, `AFP 548`, `NFS 2049`, `RDP 3389`, `ADB 5555`, `VNC 5900`, `FTP 21`, `Telnet 23`, `SMTP 25`, `POP3 110`, `IMAP 143`) и `BitTorrent`.
  - Локальная сеть (`10.*`, `172.16–31.*`, `192.168.*`, `localhost`) всегда идёт мимо бесплатного прокси.
  - DNS шифруется через DoH/DoT внутри туннеля.
  - Узлы с `allowInsecure=1` помечаются бейджем `INSECURE`; есть переключатель **«Только проверенный TLS / Reality»**.
  - На Android отключено резервное копирование (`android:allowBackup="false"`), а HTTP без TLS разрешён только к `127.0.0.1` (`network_security_config.xml`).
  - На ПК панель управления слушает строго `127.0.0.1` и защищена случайным токеном `X-Natelefon-Token`; прокси Windows автоматически восстанавливается при выходе / `Ctrl+C`.

## Источники подписок (`sources.json`)

Список источников хранится в [sources.json](sources.json) и легко редактируется как в файле, так и внутри приложения. Ссылки `github.com/.../blob/...` автоматически преобразуются в `raw.githubusercontent.com/...`.

## Структура репозитория

- `rust_core/` — общее ядро на Rust (`parser.rs`, `sources.rs`, `health.rs`, `config_gen.rs`, `fallback.rs`, `cache.rs`, `jni_bridge.rs`).
- `pc_app/` — нативный десктоп-клиент Windows на Rust (`engine.rs`, `proxy.rs`, `ui.rs`, `main.rs`).
- `android/` — Android-приложение (Kotlin + Jetpack Compose + `VpnService`).
- `sources.json` — конфигурация источников подписок.
- `build.ps1` / `build-pc.ps1` — скрипты сборки под Android и ПК.
