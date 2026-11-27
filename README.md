<!-- AutoSort — by MaDi75 -->
<div align="center">

<img src="src-tauri/icons/128x128.png" width="88" alt="AutoSort">

# AutoSort

Раскладывает скачанные файлы по папкам. Работает в трее.

![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=flat-square)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-stable-CE422B?style=flat-square)

[**Скачать для Windows**](https://github.com/MaDi75/AutoSort/releases/latest)

<img src="docs/demo.webp" width="860" alt="Демонстрация">

<sub><a href="docs/demo.mp4">Видео в полном качестве</a></sub>

</div>

## Возможности

| | |
|---|---|
| **Сортировка** | Файл переносится сразу после окончания загрузки. Недокачанные файлы не трогаются |
| **Правила** | Маски имён и расширения, проверка «куда попадёт файл» прямо в редакторе |
| **История** | Каждое перемещение можно отменить |
| **Статистика** | Объём по категориям, место на диске, активность за 30 дней |
| **Дубликаты** | Поиск по содержимому, удаление в Корзину |
| **Трей** | Пауза, ручной запуск, автозапуск вместе с Windows |
| **Обновления** | Новые версии ставятся из программы в один клик, пакет проверяется подписью |

## Скриншоты

<table>
  <tr>
    <td><img src="docs/rules.webp" alt="Правила"></td>
    <td><img src="docs/stats.webp" alt="Статистика"></td>
    <td><img src="docs/settings.webp" alt="Настройки"></td>
  </tr>
  <tr align="center">
    <td>Правила</td>
    <td>Статистика</td>
    <td>Настройки</td>
  </tr>
</table>

## Установка

Скачайте `AutoSort_x.y.z_x64-setup.exe` со страницы [Releases](https://github.com/MaDi75/AutoSort/releases/latest) и запустите. Права администратора не нужны.

Windows может показать предупреждение SmartScreen: установщик не подписан сертификатом. Нажмите «Подробнее» → «Выполнить в любом случае».

## Сборка

```sh
npm install
npm run build
```

Нужны Rust и Node.js. Установщик собирается в `target/release/bundle/nsis/`.

Настройки хранятся локально в `%APPDATA%\AutoSort`. В сеть программа ничего не отправляет.

---

<div align="center"><sub>© 2026 MaDi75 · <a href="LICENSE">Лицензия</a></sub></div>
