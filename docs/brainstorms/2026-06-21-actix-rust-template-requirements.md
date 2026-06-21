# Requirements: Template Proyek Actix-web + PostgreSQL (Modular Enterprise)

**Tanggal:** 2026-06-21
**Status:** Siap untuk planning/scaffolding
**Tipe:** Template / arsitektur (greenfield — repo kosong)

## Ringkasan

Membuat template proyek Rust berbasis **Actix-web** dengan arsitektur modular berlapis
(controller → service → repository, dengan DTO) dan koneksi **PostgreSQL** via **sqlx**.
Setiap domain dibungkus dalam satu folder modul (mis. `modules/health`) yang berisi
controller, service, DTO, dan repository beserta unit test-nya. Integration test diletakkan
terpisah di `tests/integrations/`. Template menyertakan 3 modul contoh — `health`, `users`
(CRUD), dan `auth` (JWT) — agar pola arsitektur langsung terdemonstrasi dan bisa direplikasi.

## Tujuan (Goals)

- Titik awal proyek API enterprise yang konsisten, testable, dan mudah direplikasi per modul.
- Memisahkan tanggung jawab secara tegas: HTTP (controller) ↔ logic (service) ↔ data (repository).
- Service dapat di-unit-test tanpa database (mock repository).
- Integration test menjalankan alur nyata terhadap PostgreSQL.
- Mendemonstrasikan koneksi PostgreSQL dan pola repository melalui modul contoh nyata.

## Non-Goals

- Bukan framework/library publik — ini template internal sebagai titik awal.
- Tidak menargetkan multi-database; fokus PostgreSQL.
- Tidak (untuk versi awal) memecah menjadi Cargo workspace multi-crate.

## Keputusan Arsitektur

| Area | Keputusan | Catatan |
|------|-----------|---------|
| Web framework | Actix-web | — |
| Akses DB | **sqlx** (async, compile-time checked query) | PostgreSQL, `PgPool` |
| Repository | Trait + impl konkret sqlx | Service depend pada trait, bukan impl |
| Unit test service | Mock via **mockall** | Tanpa DB nyata |
| Konvensi modul | **`mod.rs` per folder** | Folder modul mandiri & portabel |
| Crate layout | Single crate: `src/lib.rs` + `src/main.rs` tipis | Integration test import crate sebagai library |
| Error handling | `thiserror` → `AppError` global impl `actix_web::ResponseError` | Body error JSON konsisten |
| Routing | `fn configure(cfg: &mut ServiceConfig)` **di dalam `controller.rs`** tiap modul | Tidak ada `routes.rs` terpisah |
| Auth | JWT stateless, password hash **argon2**, custom extractor route terproteksi | `jsonwebtoken` |

### Jawaban atas pertanyaan "perlukah `modules.rs` di tiap module?"

**Tidak ada `modules.rs`.** Yang dipakai adalah **`mod.rs` di tiap folder modul**.
- `src/modules/mod.rs` mendeklarasikan modul-modul: `pub mod health; pub mod users; pub mod auth;`
- `src/modules/health/mod.rs` mendeklarasikan & re-export sub-komponennya:
  `pub mod controller; pub mod service; pub mod dto; pub mod repository;`

Konsekuensi: setiap folder modul self-contained — memindahkan/menghapus modul cukup
memindahkan folder-nya, dan deklarasi modul ikut di dalam folder (bukan di file sibling terpisah).

## Struktur Folder Target

```
.
├── Cargo.toml
├── CLAUDE.md                   # panduan AI: arsitektur, konvensi, perintah build/test
├── README.md                   # overview proyek, setup, cara jalan & test
├── .env.example
├── docker-compose.yml          # PostgreSQL + Redis lokal
├── Dockerfile                  # multi-stage build
├── migrations/                 # sqlx-cli migrations (users, auth, dst)
├── src/
│   ├── main.rs                 # entrypoint tipis: load config, jalankan server
│   ├── lib.rs                  # re-export + app factory (build App / configure)
│   ├── config.rs               # Config dari env (dotenvy)
│   ├── error.rs                # AppError + impl ResponseError
│   ├── db.rs                   # buat PgPool, jalankan migrations
│   ├── observability.rs        # init tracing (JSON), setup metrics/Prometheus exporter
│   ├── middleware/             # cross-cutting middleware
│   │   ├── mod.rs
│   │   ├── request_logging.rs  # request_id + structured request/response logging & tracing
│   │   ├── rate_limit.rs       # rate limiting berbasis Redis (429 + Retry-After)
│   │   └── auth.rs             # auth guard / extractor JWT untuk route terproteksi
│   └── modules/
│       ├── README.md           # konteks AI: daftar modul + pola berlapis yang dipakai
│       ├── mod.rs              # pub mod health; users; auth;
│       ├── health/
│       │   ├── README.md       # konteks AI: tujuan & cakupan modul health
│       │   ├── mod.rs          # pub mod controller; service; dto; (repository opsional)
│       │   ├── controller.rs   # handler + fn configure(cfg) + #[cfg(test)] unit test
│       │   ├── service.rs      # logic + #[cfg(test)] unit test (pakai mock repo)
│       │   └── dto.rs
│       ├── users/
│       │   ├── README.md       # konteks AI: tujuan & cakupan modul users
│       │   ├── mod.rs
│       │   ├── controller.rs
│       │   ├── service.rs
│       │   ├── dto.rs
│       │   └── repository.rs   # trait UsersRepository + impl sqlx
│       └── auth/
│           ├── README.md       # konteks AI: tujuan & cakupan modul auth
│           ├── mod.rs
│           ├── controller.rs   # login/register handler + configure(cfg)
│           ├── service.rs      # verifikasi password, terbitkan JWT
│           ├── dto.rs          # LoginRequest, TokenResponse, Claims
│           ├── repository.rs   # akses kredensial user
│           └── jwt.rs          # encode/decode + extractor route terproteksi
└── tests/
    ├── README.md               # konteks AI: strategi & cara jalan integration test
    └── integrations/           # integration test (PostgreSQL + Redis nyata, 3rd-party di-mock)
```

## Pola per Lapisan

- **Controller** (`controller.rs`): handler Actix + `fn configure(cfg: &mut ServiceConfig)`
  untuk mendaftarkan route. Parse/validasi DTO request, panggil service, map hasil ke `HttpResponse`.
- **Service** (`service.rs`): logic domain. Depend pada **trait repository** (bukan impl).
  Kembalikan `Result<T, AppError>`. Di-unit-test dengan mock repo (mockall).
- **DTO** (`dto.rs`): struct request/response (serde) + anotasi `validator`. Terpisah dari entity DB.
- **Repository** (`repository.rs`): `trait XxxRepository` (async) + `struct XxxRepositoryImpl`
  yang memegang `PgPool` dan menulis query sqlx. Opsional per modul (mis. `health` boleh tanpa repo).

## Middleware & Observability

- **Middleware** diregistrasi di app factory (`lib.rs`) dan tinggal di `src/middleware/`:
  - `request_logging` — generate `request_id`, log request/response terstruktur + buat tracing span.
  - `rate_limit` — pembatas laju berbasis Redis; tolak dengan `429 Too Many Requests` + `Retry-After`.
  - `auth` — guard/extractor JWT untuk route terproteksi.
- **Structured logs** — `tracing` di-init di `observability.rs` dengan formatter JSON; semua log
  membawa konteks (request_id, span fields) sehingga mudah diparse oleh log aggregator.
- **Observability**:
  - Health: `/health` (liveness) & `/health/ready` (readiness — ping DB & Redis) di modul `health`.
  - Metrics: `/metrics` format Prometheus, di-setup di `observability.rs`.
  - Request tracing: korelasi via `request_id`/trace id di seluruh log & span satu request.

## Dokumentasi & Konteks AI

- **`CLAUDE.md`** (root): panduan untuk AI agent — ringkasan arsitektur, konvensi modul
  (`mod.rs` per folder), pola berlapis (controller/service/repository/DTO), middleware &
  observability, aturan testing (positives/negatives/edge cases), dan perintah penting
  (`cargo build`, `cargo test`, `sqlx migrate run`, docker-compose).
  - **Aturan pemeliharaan (wajib dicantumkan di dalam `CLAUDE.md`):** setiap kali ada perubahan
    kode yang memengaruhi arsitektur/konvensi/perintah, **`CLAUDE.md` yang relevan harus diperbarui
    pada perubahan yang sama** agar konteks AI tetap akurat. Aturan ini juga berlaku untuk
    `README.md` modul/tests bila perubahan menyentuh area tersebut.
- **`README.md`** (root): overview proyek untuk manusia — cara setup, jalankan, & test.
- **`README.md` di setiap folder modul** (`src/modules/`, `src/modules/<nama>/`): konteks ringkas
  agar AI cepat paham tujuan & cakupan tiap modul tanpa membaca seluruh kode.
- **`README.md` di `tests/`**: menjelaskan strategi integration test, prasyarat (DB & Redis nyata,
  3rd-party di-mock), dan cara menjalankannya.

## Strategi & Konvensi Testing

Setiap unit test **wajib** mencakup tiga kategori: **positives**, **negatives**, dan **edge cases**.

### Struktur test (analog `describe`/`it` di TypeScript)

Rust tidak punya `describe`/`it`; pola yang sama dicapai dengan **nested `mod`** + nama fungsi
deskriptif. Pemetaannya:

| TypeScript | Rust |
|------------|------|
| `describe("method")` | `mod nama_method { use super::*; }` |
| `describe("positives" / "negatives" / "edge cases")` | `mod positives { }` / `mod negatives { }` / `mod edge_cases { }` |
| `it("...")` | `#[test] fn nama_deskriptif()` atau `#[tokio::test] async fn ...` (async) |

Contoh untuk service modul `users`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    mod create_user {                 // describe("createUser")
        use super::*;

        mod positives {               // describe("positives")
            use super::*;
            #[tokio::test]
            async fn returns_user_when_input_valid() { /* ... */ }
        }
        mod negatives {               // describe("negatives")
            use super::*;
            #[tokio::test]
            async fn returns_error_when_email_already_taken() { /* ... */ }
        }
        mod edge_cases {              // describe("edge cases")
            use super::*;
            #[tokio::test]
            async fn handles_name_at_max_length() { /* ... */ }
        }
    }
}
```

Hasil `cargo test` muncul sebagai path bertingkat, mis.
`modules::users::service::tests::create_user::negatives::returns_error_when_email_already_taken`.

### Unit test

- Diletakkan di dalam tiap file modul via `#[cfg(test)] mod tests`.
- Service diuji dengan **mock repository (mockall)** — tanpa DB.
- Wajib mencakup positives, negatives, edge cases sesuai struktur di atas.

### Integration test

- Diletakkan di `tests/integrations/`, mengimport crate sebagai library.
- **Wajib menguji full flow business logic utama** end-to-end per fitur (mis. register → login →
  akses endpoint terproteksi), bukan sekadar per-endpoint terisolasi.
- Tiap flow mencakup **positives, negatives, edge cases** (struktur nested `mod` yang sama).
- **Dependency nyata**: PostgreSQL **real** + Redis **real** (via docker-compose / `sqlx::test`).
- **Pihak ketiga di-mock** (mis. email/payment/HTTP eksternal) — bukan dipanggil sungguhan.
- Migrations dijalankan sebagai bagian setup test; perlu strategi isolasi data antar test
  (lihat Pertanyaan Terbuka).

## Fitur Pendukung (termasuk dalam scope)

- **Migrations** via **sqlx-cli** (`migrations/`), dijalankan saat startup + perintah manual `sqlx migrate run`.
- Config dari environment via **dotenvy** (`DATABASE_URL`, `REDIS_URL`, `JWT_SECRET`, port, dll) + `.env.example`.
- **Structured logging** — `tracing` + `tracing-subscriber` dengan output **JSON terstruktur**
  (field: timestamp, level, target, request_id, dll), level diatur via env.
- **Middleware** (lihat section khusus di bawah) — minimal: request logging/tracing, rate limiting, auth guard.
- **Rate limiting** — middleware pembatas laju per klien (IP/user/API key), state di **Redis**
  (sliding window / token bucket), dengan response `429` + header `Retry-After`.
- **Observability**:
  - **Health check** — endpoint liveness `/health` + readiness `/health/ready` (cek koneksi DB & Redis).
  - **Metrics** — endpoint `/metrics` format **Prometheus** (mis. crate `actix-web-prom` / `metrics` + exporter).
  - **Request tracing** — tiap request diberi `request_id`/trace id, dipropagasi ke log & span.
- **docker-compose.yml** (PostgreSQL + Redis) + **Dockerfile** multi-stage.
- **Redis** sebagai infrastruktur (rate-limit store + caching) — dipakai nyata di integration test.
- Validasi input DTO via crate **validator**.
- Dokumentasi API **OpenAPI/Swagger** via **utoipa** + Swagger UI.
- File konteks AI/manusia: `CLAUDE.md` & `README.md` root, `README.md` per folder modul, `README.md` di `tests/`.

## Modul Contoh

1. **health** — liveness/readiness check (opsional DB ping). Mendemokan modul minimal tanpa repository.
2. **users** — CRUD penuh. Mendemokan repository pattern (trait + sqlx), DTO ↔ entity, unit + integration test.
3. **auth** — register + login. Verifikasi password (argon2), terbitkan JWT (jsonwebtoken),
   custom extractor untuk melindungi route. Berbagi data user dengan modul users.

## Dependencies / Asumsi

- Crate utama: `actix-web`, `sqlx` (features: `runtime-tokio`, `postgres`, `macros`, `migrate`),
  `serde`, `thiserror`, `tokio`, `dotenvy`, `tracing`, `tracing-subscriber`, `validator`,
  `utoipa` + `utoipa-swagger-ui`, `jsonwebtoken`, `argon2`, klien **Redis** (mis. `redis`/`deadpool-redis`),
  exporter metrics Prometheus (mis. `actix-web-prom` / `metrics` + `metrics-exporter-prometheus`),
  `tracing-subscriber` dengan feature JSON (structured logs),
  dan `mockall` (dev) + library mock HTTP untuk 3rd-party (mis. `wiremock`) di integration test.
  *Versi pasti ditentukan saat planning/implementasi.*
- PostgreSQL & Redis tersedia (lokal via docker-compose) untuk pengembangan & integration test.
- Edisi Rust 2021+ (mendukung gaya modul `mod.rs`).

## Pertanyaan Terbuka (untuk planning)

- Apakah migrations dijalankan otomatis saat startup, atau hanya manual via `sqlx migrate run`?
  (Asumsi awal: otomatis saat startup + tersedia perintah manual.)
- Detail skema tabel `users` (kolom, indeks, constraint) — ditentukan di planning.
- Strategi reset/isolasi DB **dan Redis** antar integration test (per-test transaction / flush).
- Peran Redis sudah ditetapkan: **rate limiting** (store) + caching. Algoritma rate limit
  (sliding window vs token bucket) & kunci (per IP / user / API key) ditentukan di planning.
- Pihak ketiga mana yang dijadikan contoh untuk di-mock di integration test (mis. email/payment)?
- Apakah perlu refresh token di masa depan (saat ini: JWT stateless saja).
