# o2-jaeger

Прокси-сервер, обеспечивающий совместимость между [OpenObserve](https://openobserve.ai/) (хранилище трейсов) и [Jaeger UI](https://www.jaegertracing.io/)/Grafana (интерфейс отображения). Транслирует Jaeger HTTP API в SQL-запросы к OpenObserve и конвертирует ответы обратно в формат Jaeger UI JSON.

## Архитектура

```
Jaeger UI → o2-jaeger → OpenObserve API (SQL)
                ↓
         JSON ответы Jaeger UI формата
```

## Возможности

- Полная совместимость с Jaeger UI HTTP API
- Двухшаговый поиск трейсов с оптимизацией через `trace_list_index`
- Автоматический fallback на основной стрим при отсутствии `distinct_values`
- Поддержка фильтров по сервисам, операциям, длительности и тегам
- Валидация параметров запроса (trace_id, диапазон времени)
- Обработка edge-кейсов (dedup span IDs, IP-адреса, сортировка логов)
- Конфигурация через TOML и ENV переменные

## Установка

### Требования

- Rust 1.70+
- Доступ к OpenObserve с трейсами

### Сборка

```bash
cargo build --release
```

Бинарник будет доступен в `target/release/o2-jaeger`.

### Docker

#### Сборка образа

```bash
docker build -t o2-jaeger:latest .
```

#### Запуск контейнера

```bash
docker run -d \
  -p 8080:8080 \
  -e OO_ADDR="https://ob.example.com" \
  -e OO_AUTH="dXNlcjpwYXNzd29yZA==" \
  -e OO_ORG="default" \
  -e RUST_LOG="info" \
  --name o2-jaeger \
  o2-jaeger:latest
```

#### Docker Compose

```bash
# Создать .env файл
cat > .env << EOF
OO_ADDR=https://ob.mg-tx.ru
OO_AUTH=YOUR_BASE64_CREDENTIALS
OO_ORG=default
RUST_LOG=info
EOF

# Запуск
docker-compose up -d

# Просмотр логов
docker-compose logs -f

# Остановка
docker-compose down
```

## Конфигурация

### Файл конфигурации (config.toml)

```toml
[openobserve]
# URL OpenObserve сервера
addr = "https://ob.example.com"

# Base64-encoded credentials (user:password или user:token)
auth = "dXNlcjpwYXNzd29yZA=="

# Имя или ID организации (оба формата поддерживаются)
org = "default"

# Название стрима с трейсами
trace_stream = "default"

# Стрим с индексом trace_id для быстрого поиска
trace_list_index_stream = "trace_list_index"

# Стрим с distinct values для списка сервисов
distinct_values_stream = "distinct_values_traces_default"

# Диапазон поиска при получении деталей трейса (в часах)
default_trace_detail_search_range_time = 24

# Максимальный диапазон для UI поиска (в часах)
default_queryui_max_search_range_time = 1

# Лимиты для различных запросов
default_servicename_size = 1000
default_operationname_size = 10000
default_span_size = 10000
```

### ENV переменные

Все ENV переменные имеют префикс `OO_` и переопределяют значения из TOML:

| Переменная | Описание | Пример |
|------------|----------|--------|
| `OO_ADDR` | URL OpenObserve | `https://ob.example.com` |
| `OO_AUTH` | Base64 credentials | `dXNlcjpwYXNzd29yZA==` |
| `OO_ORG` | Организация | `default` или ID |
| `OO_TRACE_STREAM` | Стрим трейсов | `default` |
| `OO_TRACE_LIST_INDEX_STREAM` | Индексный стрим | `trace_list_index` |
| `OO_DISTINCT_VALUES_STREAM` | Стрим distinct values | `distinct_values_traces_default` |
| `OO_DEFAULT_TRACE_DETAIL_SEARCH_RANGE_TIME` | Диапазон поиска (часы) | `24` |
| `OO_DEFAULT_QUERYUI_MAX_SEARCH_RANGE_TIME` | Макс. диапазон UI (часы) | `1` |
| `OO_DEFAULT_SERVICENAME_SIZE` | Лимит сервисов | `1000` |
| `OO_DEFAULT_OPERATIONNAME_SIZE` | Лимит операций | `10000` |
| `OO_DEFAULT_SPAN_SIZE` | Лимит спанов | `10000` |

### Пример запуска с ENV

```bash
export OO_ADDR="https://ob.mg-tx.ru"
export OO_AUTH="YWRtaW5AZXhhbXBsZS5jb206Q29tcGxleFBhc3MjMTIz"
export OO_ORG="default"
./o2-jaeger
```

## Использование

### Запуск

```bash
# С дефолтным конфигом (config.toml в текущей директории)
./o2-jaeger

# Указать путь к конфигу
CONFIG_PATH=/etc/o2-jaeger/config.toml ./o2-jaeger
```

Сервер слушает на `0.0.0.0:8080`.

### API Endpoints

#### GET /api/services

Получить список всех сервисов.

**Ответ:**
```json
{
  "data": ["service-a", "service-b"],
  "total": 2,
  "limit": 0,
  "offset": 0,
  "errors": []
}
```

#### GET /api/services/{service_name}/operations

Получить список операций для сервиса.

**Query Parameters:**
- `spanKind` (optional) - фильтр по типу спана
- `searchType` (optional) - тип поиска (`ui` или `reports`)

**Ответ:**
```json
{
  "data": ["GET /api/users", "POST /api/users"],
  "total": 2,
  "limit": 0,
  "offset": 0,
  "errors": []
}
```

#### GET /api/traces

Поиск трейсов по параметрам.

**Query Parameters:**

| Параметр | Описание | Пример |
|----------|----------|--------|
| `service` | Имя сервиса | `my-service` |
| `operation` | Имя операции | `GET /api/users` |
| `start` | Начальное время (микросекунды) | `1704067200000000` |
| `end` | Конечное время (микросекунды) | `1706659200000000` |
| `limit` | Максимальное количество трейсов | `20` |
| `minDuration` | Минимальная длительность | `100ms`, `1s`, `1m` |
| `maxDuration` | Максимальная длительность | `500ms`, `5s` |
| `tags` | JSON с тегами | `{"http.status_code":"200"}` |
| `version` | Версия поиска | `v3`, `v4`, `report` |

**Специальные теги:**
- `error:true` → автоматически маппится на `span_status='ERROR'`

**Ограничения:**
- Диапазон поиска не более 1 часа 5 минут
- Trace ID в hex формате, максимум 32 символа

**Пример:**
```bash
curl 'http://localhost:8080/api/traces?service=my-service&start=1704067200000000&end=1704067500000000&limit=10'
```

#### GET /api/traces/{trace_id}

Получить конкретный трейс по ID.

**Path Parameters:**
- `trace_id` - ID трейса (hex, max 32 символа)

**Query Parameters:**
- `startTime` (optional) - начало диапазона поиска
- `endTime` (optional) - конец диапазона поиска

**Пример:**
```bash
curl 'http://localhost:8080/api/traces/abc123def456'
```

**Ответ:**
```json
{
  "data": [{
    "traceID": "abc123def456",
    "spans": [...],
    "processes": {
      "p1": {
        "serviceName": "my-service",
        "tags": [...]
      }
    },
    "warnings": []
  }],
  "total": 1,
  "limit": 0,
  "offset": 0,
  "errors": []
}
```

## Особенности реализации

### Двухшаговый поиск

Для эффективного поиска трейсов используется двухшаговая схема:

1. **Шаг 1:** Запрос к `trace_list_index` стриму для получения списка `trace_id`
2. **Шаг 2:** Запрос к основному стриму с `trace_id IN (...)` для получения всех спанов

Если заданы фильтры по операциям, длительности или тегам — поиск выполняется сразу по основному стриму.

### Fallback механизм

При запросе списка сервисов/операций через `distinct_values` стрим:
- Если стрим не найден (`Search stream not found`) — автоматический fallback на основной `trace_stream`
- Это обеспечивает работу даже без предварительной настройки distinct values

### Search Types

Параметр `version` влияет на тип поиска:

| Version | search_type | skip_wal |
|---------|-------------|----------|
| `v3` | `reports` | `true` |
| `v4` | `reports` | `false` |
| `report` | `reports` | `false` |
| (other) | `ui` | `false` |

### Обработка Span'ов

При конвертации из OpenObserve в Jaeger UI формат применяются adjusters:

1. **Span ID Dedup** — удаляет спаны с дублирующимися `span_id` (оставляет первый)
2. **IP Tag Adjuster** — конвертирует числовые IP в строковый формат (`a.b.c.d`)
3. **Sort Log Fields** — сортирует логи по timestamp внутри каждого спана
4. **Normalize References** — удаляет self-references и дубликаты

### Парсинг времени

Временные метки могут передаваться в:
- **Микросекундах** (≥16 цифр) — используются как есть
- **Секундах** (<16 цифр) — автоматически конвертируются в микросекунды

### Обработка ошибок

Все ошибки возвращаются в стандартном Jaeger формате:

```json
{
  "data": [],
  "total": 0,
  "limit": 0,
  "offset": 0,
  "errors": [{"code": 400, "msg": "Invalid parameter: ..."}]
}
```

## Структура проекта

```
src/
├── main.rs              # Точка входа, инициализация сервера
├── config.rs            # Загрузка конфигурации (TOML + ENV)
├── error.rs             # Тип ошибок и обработка
├── openobserve/
│   ├── mod.rs           # OpenObserveService (HTTP клиент)
│   └── types.rs         # Типы запросов/ответов OO
├── jaeger/
│   ├── mod.rs           # JaegerService (бизнес-логика)
│   ├── types.rs         # UITrace, UISpan, etc.
│   ├── to_domain.rs     # Конвертация OO → Jaeger
│   └── adjusters.rs     # Обработка трейсов
└── handlers/
    ├── mod.rs           # Роутер Axum
    ├── query_parser.rs  # Парсинг параметров запроса
    ├── services.rs      # GET /api/services, /operations
    └── traces.rs        # GET /api/traces, /traces/:id
```

## Тестирование

```bash
# Запуск всех тестов
cargo test

# Тесты с выводом
cargo test -- --nocapture

# Конкретный модуль
cargo test jaeger::
```

## Логирование

Уровень логирования настраивается через `RUST_LOG`:

```bash
RUST_LOG=debug ./o2-jaeger
RUST_LOG=o2_jaeger=trace ./o2-jaeger
```

Медленные запросы к OpenObserve (>4 секунд) автоматически логируются с уровнем `WARN`.

## Лицензия

MIT
