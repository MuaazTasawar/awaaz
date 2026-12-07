# Awaaz (آواز)

> A voice-first business assistant for Pakistani shopkeepers: speak a voice note to a WhatsApp number, and Awaaz understands it, keeps the books and the stock, and answers back in the same language, in text and in voice.

---

## Table of Contents

1. [Overview](#overview)
2. [Is there a web interface?](#is-there-a-web-interface)
3. [Assignment Compliance Matrix](#assignment-compliance-matrix)
4. [Tech Stack](#tech-stack)
5. [Features](#features)
6. [System Architecture](#system-architecture)
7. [How a Voice Note Is Processed](#how-a-voice-note-is-processed)
8. [The Conversation State Machine](#the-conversation-state-machine)
9. [Data Model](#data-model)
10. [Business Rules](#business-rules)
11. [Languages](#languages)
12. [Security and Safety Design](#security-and-safety-design)
13. [Background Jobs](#background-jobs)
14. [Project Structure](#project-structure)
15. [Module Reference](#module-reference)
16. [Getting Started](#getting-started)
17. [Connecting WhatsApp (Meta Cloud API)](#connecting-whatsapp-meta-cloud-api)
18. [Environment Variables](#environment-variables)
19. [Provider Choices](#provider-choices)
20. [Testing](#testing)
21. [Deployment](#deployment)
22. [Using Awaaz: Example Conversations](#using-awaaz-example-conversations)
23. [Troubleshooting](#troubleshooting)
24. [Known Limitations](#known-limitations)
25. [Roadmap](#roadmap)
26. [Phase Build History](#phase-build-history)
27. [Contributing](#contributing)
28. [License](#license)

---

## Overview

Awaaz is a backend service written in Rust whose **only user interface is a WhatsApp number**. A shopkeeper who cannot comfortably read or type sends a voice note in Urdu, Punjabi, Pashto, Sindhi, Saraiki, Balochi, Hindi or English. Awaaz transcribes the audio with a speech-to-text engine, uses a language model to turn the transcript into one structured business command, reads the command back for confirmation, and only then records it: sales, purchases, expenses, credit (udhaar), customer dues, supplier payments, stock levels, tasks for employees, and reports.

It exists because many small business owners keep their accounts in their memory. Ordinary accounting apps need reading, typing and menus. Awaaz needs only speech, and WhatsApp is already on their phone.

Design principles:

- **The owner only speaks.** There is nothing to install, no dashboard and no commands to learn.
- **Never record a wrong entry silently.** Missing details trigger a question, and every change to the books is read back and waits for a "yes" (a button tap or the spoken word "haan").
- **Money and quantities are exact.** Money is stored as integer paisa and quantities as integer thousandths of a unit. The model never does arithmetic; our code multiplies quantity by price.
- **Everything is replaceable.** Speech-to-text, language understanding and text-to-speech are standard OpenAI-style HTTP APIs behind small traits. Groq, OpenAI, Gemini, Ollama, OpenRouter or Anthropic can be swapped in through `.env`.

---

## Is there a web interface?

**No, and that is deliberate.** The assignment states that the user "should not need a separate application, a dashboard, or the ability to read and write" and that WhatsApp is "the only required user-facing interface." Awaaz follows that literally.

The only HTTP endpoints the server exposes are for machines:

| Endpoint | Purpose |
|---|---|
| `GET /health` | Returns `ok`. Used by Docker's health check and uptime monitors. |
| `GET /webhook` | Meta's one-time webhook verification handshake. |
| `POST /webhook` | Every incoming WhatsApp event (signature-verified). |

An optional read-only admin dashboard is listed in the [Roadmap](#roadmap), but it is not part of the product and not needed to use it.

---

## Assignment Compliance Matrix

Mapping of the requirements in *Assignment 03: AI-Powered WhatsApp Business Assistant* to this implementation.

| Requirement | Status | Where |
|---|---|---|
| WhatsApp is the only user-facing interface | Done | `src/whatsapp/*`; no web UI exists |
| Understand natural voice in Urdu, Pashto, Punjabi, Sindhi | Done | `src/stt/`, `src/nlp/` |
| Hindi | Done | Whisper detects it; full Hindi replies in `src/i18n/more.rs` |
| Saraiki | Partial | Understood on a best-effort basis (see [Languages](#languages)); Saraiki replies need native review |
| Balochi | Partial | Understood on a best-effort basis; answered in Urdu |
| No fixed commands; conversational speech | Done | Language model extracts intent from free speech |
| Ask for clarification instead of recording wrong data | Done | `NeedInfo` follow-up questions plus read-back confirmation |
| Inventory: add products, check stock, update quantities | Done | `src/services/inventory.rs`, `adjust_stock` and `query_stock` intents |
| Sales and purchases adjust inventory | Done | `record_trade` saves money and stock in one database transaction |
| Income, expenses, credit sales, customer dues, supplier payments | Done | `src/services/ledger.rs` |
| Spoken reports (stock, sales, balances, daily performance) | Done | `src/services/reports.rs`, `src/i18n/` |
| Voice reply (preferred) | Done | `src/tts.rs`, enabled with `VOICE_REPLIES=true` |
| Worked example: "10 kilo cheeni, 180 rupay kilo" gives Rs 1,800 and sugar -10 kg | Done and tested | `tests/inventory_flow.rs::sugar_scenario_from_the_assignment` |

---

## Tech Stack

| Layer | Technology |
|---|---|
| Frontend (the only one) | WhatsApp, through the Meta WhatsApp Cloud API |
| Language / runtime | Rust (edition 2021), Tokio async runtime |
| Web framework | axum 0.8, tower-http (request tracing) |
| Database | PostgreSQL 16, accessed with sqlx 0.8 (runtime-checked queries, embedded migrations) |
| HTTP client | reqwest 0.12 with rustls (no OpenSSL needed) |
| Speech-to-text | Any OpenAI-compatible `/audio/transcriptions` endpoint (Whisper): OpenAI `whisper-1`, or Groq `whisper-large-v3` |
| Language understanding | Any OpenAI-compatible `/chat/completions` endpoint (JSON mode): OpenAI `gpt-4o-mini`, Groq, Gemini, Ollama, OpenRouter; or Anthropic's Messages API with a forced tool call |
| Text-to-speech | Any OpenAI-compatible `/audio/speech` endpoint (`gpt-4o-mini-tts`, Ogg/Opus output) |
| Webhook security | HMAC-SHA256 signature check (`X-Hub-Signature-256`) |
| Serialization / time / ids | serde, serde_json, chrono, uuid |
| Logging and errors | tracing, tracing-subscriber, thiserror, anyhow |
| Packaging | Docker (multi-stage build), docker-compose |
| Local tunnel for development | ngrok (or any HTTPS tunnel) |

---

## Features

**Voice and conversation**
- Natural spoken instructions in eight languages; no fixed phrases.
- Speech language is auto-detected; replies follow the language the person actually speaks.
- Read-back before every change, answered by button tap or by voice ("haan", "nahi", "ji", "theek hai", "کائنی" and more).
- Follow-up questions when something is missing (amount, name, item, quantity, unit). Follow-up answers are merged with the original voice note.
- "Which one?" lists when a spoken name matches several customers, employees, tasks or products.
- Replies are short, plain text with `label: value` lines, plus an optional spoken copy.

**Accounts**
- Sales and expenses, cash or on credit (udhaar).
- Payments received from customers and payments made to suppliers.
- Running customer and supplier balances (who owes whom).
- Cash-in-hand calculation that correctly ignores credit entries until they are paid.
- Reports for today, the last 7 days and this month: sales, expenses, profit, receipts, payments, cash, receivables, payables, tasks, and the biggest debtors and creditors.

**Inventory**
- Add products by speaking; the first use creates the product.
- Itemized sales and purchases: quantity, unit, rate per unit. Total is computed by code.
- Stock goes down on a sale and up on a purchase; manual add, recount ("sugar is finished" = 0) and remove for damaged goods.
- Unit conversion: gram, ml, dozen, maund, and more to a base unit.
- Stock questions: one item or the whole list.
- Audit trail: every stock change is stored as a movement row.

**Team**
- Owner registers automatically on first message (allowlisted numbers).
- Owner adds employees by voice ("add Bilal, 0300 1234567").
- Owner assigns tasks with due dates ("tell Bilal to deliver to Lahore tomorrow"); the employee is notified on WhatsApp.
- Employees finish their own tasks by voice; the owner is notified. Employees see only their own tasks and the stock, never the money.

**Operations**
- Evening daily summary to each owner, once per day, in their language. Uses an approved template message when WhatsApp's 24-hour window is closed.
- Dry-run mode: replies go to `outbox.txt` and spoken replies to `outbox-audio/`, so everything can be demonstrated without Meta delivering messages.
- Duplicate webhook deliveries are ignored; double "yes" cannot save an entry twice.
- Docker image with health check, graceful shutdown on SIGTERM, non-root user.

---

## System Architecture

### System context

```mermaid
flowchart LR
    U["Shopkeeper's phone<br/>WhatsApp app"] <-->|"voice notes, text, button taps<br/>text + voice replies"| WA["WhatsApp Cloud API<br/>(Meta)"]
    WA <-->|"HTTPS webhook + Graph API"| PUB["Public HTTPS address<br/>(ngrok or reverse proxy)"]
    PUB <--> APP

    subgraph HOST["Docker host / your PC"]
        APP["Awaaz<br/>Rust + axum<br/>port 8090"]
        DB[("PostgreSQL 16<br/>port 5432 internal")]
        APP <-->|"sqlx"| DB
    end

    APP -->|"voice note audio"| STT["Speech-to-text<br/>Whisper API"]
    APP -->|"transcript + context"| NLP["Language model<br/>JSON command"]
    APP -->|"reply text"| TTS["Text-to-speech<br/>Ogg/Opus"]
```

The same picture in plain text:

```
  Shopkeeper's phone (WhatsApp)
            |  voice note / text / button tap          ^  text + voice replies
            v                                          |
  +-----------------------------+            +-----------------------+
  |   WhatsApp Cloud API (Meta) | <--------> |  Graph API (send,     |
  |   webhook: POST /webhook    |            |  media download)      |
  +--------------+--------------+            +-----------+-----------+
                 | HTTPS (ngrok / reverse proxy)         ^
                 v                                       |
  +--------------------------------------------------------------------+
  |                      AWAAZ  (Rust, axum, tokio)                    |
  |                                                                    |
  |  webhook  ->  signature check -> parse -> de-duplicate -> spawn    |
  |  pipeline ->  identify user -> STT -> understand -> validate       |
  |               -> ask / read back -> confirm -> save -> reply       |
  |  scheduler -> daily summary, expiry, cleanup                       |
  +---------+----------------+-----------------+-----------------------+
            |                |                 |
            v                v                 v
   +----------------+  +--------------+  +------------------+
   |  PostgreSQL 16 |  | STT (Whisper)|  | NLP (chat model) |   + TTS
   +----------------+  +--------------+  +------------------+
```

### Layers inside the service

```mermaid
flowchart TB
    subgraph EDGE["Edge: what talks to the outside"]
        W["whatsapp/<br/>webhook, signature, payload, client"]
        S["stt/<br/>Whisper client"]
        N["nlp/<br/>intent, prompt, OpenAI-compatible and Anthropic clients"]
        T["tts.rs<br/>speech synthesis"]
    end

    subgraph ORCH["Orchestration"]
        P["handlers/pipeline.rs<br/>conversation logic"]
        C["handlers/confirm.rs<br/>executes confirmed actions"]
        SCH["scheduler.rs<br/>background jobs"]
    end

    subgraph DOMAIN["Domain services (business rules)"]
        L["services/ledger.rs"]
        I["services/inventory.rs"]
        TK["services/tasks.rs"]
        R["services/reports.rs"]
        O["services/onboarding.rs"]
    end

    subgraph DATA["Data"]
        M["models/*<br/>typed SQL access"]
        DB[("PostgreSQL")]
    end

    I18["i18n/<br/>all words in 7 languages"]

    W --> P
    P --> S
    P --> N
    P --> DOMAIN
    P --> C
    C --> DOMAIN
    SCH --> R
    SCH --> W
    DOMAIN --> M
    M --> DB
    P --> I18
    C --> I18
    P --> W
    W --> T
```

The rules this layering enforces:

- `whatsapp/`, `stt/`, `nlp/` and `tts` know about the outside world and nothing about accounting.
- `services/` know the business rules and the database, but nothing about WhatsApp or languages.
- `handlers/` glue them together; all user-visible words live in `i18n/`.
- `models/` hold SQL only, no decisions.

---

## How a Voice Note Is Processed

```mermaid
sequenceDiagram
    autonumber
    actor U as Shopkeeper
    participant WA as WhatsApp Cloud API
    participant H as Awaaz webhook
    participant P as Pipeline
    participant STT as Speech-to-text
    participant LLM as Language model
    participant DB as PostgreSQL

    U->>WA: voice note "10 kilo cheeni 180 rupay kilo bechi"
    WA->>H: POST /webhook (signed JSON)
    H->>H: verify HMAC signature
    H->>DB: claim message id (de-duplicate)
    H-->>WA: 200 OK immediately
    H->>P: spawn background task
    P->>DB: find user by phone number
    P->>WA: download audio (media id to URL to bytes)
    P->>STT: audio
    STT-->>P: transcript + detected language
    P->>DB: load employee, customer and product names
    P->>LLM: transcript + names + today's date
    LLM-->>P: JSON command (intent, item, quantity, unit, unit_price)
    P->>P: check role, validate, compute total = quantity x rate
    P->>DB: save pending action (read-back)
    P->>WA: read-back text + Yes/No buttons (+ voice)
    U->>WA: "haan" (tap or voice)
    WA->>H: POST /webhook
    H->>P: spawn task
    P->>DB: claim pending action (only one caller wins)
    P->>DB: one transaction: ledger entry + stock change + stock movement
    P->>WA: "Saved. Sale Rs 1,800. Sugar: 90 kg in stock" (+ voice)
```

Key points:

1. **Fast acknowledgement.** The webhook answers `200` immediately and does the real work in a background task, because Meta retries slow webhooks.
2. **Idempotency.** Every WhatsApp message id is stored in `processed_messages` with `ON CONFLICT DO NOTHING`, so a redelivered message is processed once.
3. **Nothing is saved before "yes".** The pending action contains fully resolved data (real customer, real product, paisa and milli-units).
4. **One transaction.** The ledger row, party balance, stock level and stock movement are committed together or not at all.

### Worked example: the assignment's own scenario

Spoken: *"Aaj 10 kilo cheeni 180 rupay kilo ke hisaab se bechi hai."*

| Step | Result |
|---|---|
| Transcript | `aaj 10 kilo cheeni 180 rupay kilo ke hisaab se bechi hai` |
| Model output | `intent: record_transaction, kind: sale, item: Sugar, quantity: 10, unit: kilo, unit_price: 180, amount: null` |
| Unit conversion | `kilo` becomes base unit `kg`; 10 kg becomes `10_000` milli-kg |
| Total computed by code | 10 x 180 = Rs 1,800 = `180_000` paisa (the model's own total, if any, is ignored) |
| Product match | `Sugar` found among known products (the model is told that *cheeni* means *sugar*) |
| Read-back | `Sale / Item: Sugar / Quantity: 10 kg / Rate: Rs 180/kg / Amount: Rs 1,800 / Save this?` |
| After "haan" | Cash +Rs 1,800; sugar stock 100 kg becomes 90 kg; one `stock_movements` row of -10,000 |
| Reply | `Saved ✅  Sale: Rs 1,800  Cash: ...  Sugar: 90 kg in stock` |

If the quantity or unit were missing, Awaaz would ask for it instead of guessing.

---

## The Conversation State Machine

Each user has at most one open "pending action" at a time, stored in `pending_actions`.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> NeedInfo: command is missing a detail<br/>(ask a question)
    Idle --> Confirm: command is complete<br/>(read back + Yes/No)
    Idle --> Idle: query or report<br/>(answer immediately)

    NeedInfo --> NeedInfo: still missing<br/>(attempt 2, 3)
    NeedInfo --> Confirm: new words merged with old,<br/>command now complete
    NeedInfo --> Idle: user says no<br/>or after 3 attempts

    Confirm --> Saved: yes (tap or voice)
    Confirm --> Idle: no (tap or voice)
    Confirm --> Idle: something else said<br/>(old read-back dropped,<br/>new command handled)
    Confirm --> Idle: expired after 15 minutes

    Saved --> Idle: reply sent
    Saved --> Confirm: technical failure<br/>(item reopened, say yes again)
```

Details:

- **Single claim.** Moving a pending action to `confirmed` is an atomic `UPDATE ... WHERE status = 'pending'`. Tapping "Yes" twice, or saying it twice, saves once.
- **Merge, don't restart.** A follow-up answer is appended to the saved transcript and the whole text is understood again: *"Ali ko maal udhaar becha"* + *"dhai hazaar"* becomes a complete entry.
- **Give up politely.** After 3 follow-up questions in a row the bot cancels and asks the user to start again.
- **Failure safe.** If saving fails for a technical reason, the pending action is released back so "yes" can be said again.

---

## Data Model

```mermaid
erDiagram
    businesses ||--o{ users : has
    businesses ||--o{ parties : has
    businesses ||--o{ products : has
    businesses ||--o{ transactions : has
    businesses ||--o{ tasks : has
    businesses ||--o{ pending_actions : has
    users ||--o{ transactions : records
    users ||--o{ tasks : "assigns / receives"
    users ||--o| user_activity : "last message"
    users ||--o{ pending_actions : "open question"
    parties ||--o{ transactions : "customer or supplier"
    products ||--o{ transactions : "item sold or bought"
    products ||--o{ stock_movements : "every change"
    transactions ||--o{ stock_movements : "caused by"

    businesses {
        uuid id PK
        text name
        text language
    }
    users {
        uuid id PK
        uuid business_id FK
        text phone UK
        text name
        text role "owner or employee"
        text language
        bool is_active
    }
    parties {
        uuid id PK
        uuid business_id FK
        text name
        text normalized_name
        bigint balance_paisa "positive: they owe us"
    }
    transactions {
        uuid id PK
        uuid business_id FK
        uuid party_id FK
        uuid user_id FK
        text kind "sale expense payment_received payment_made"
        bigint amount_paisa
        bool on_credit
        date occurred_on "Pakistan business day"
        uuid product_id FK
        bigint quantity_milli
        text unit
        text transcript
    }
    products {
        uuid id PK
        uuid business_id FK
        text name
        text normalized_name
        text unit "kg litre piece packet box bag carton bottle meter"
        bigint stock_milli
    }
    stock_movements {
        uuid id PK
        uuid product_id FK
        uuid transaction_id FK
        bigint delta_milli
        text reason "sale purchase set add remove"
    }
    tasks {
        uuid id PK
        uuid assigned_by FK
        uuid assignee_id FK
        text title
        text status "open done cancelled"
        date due_date
    }
    pending_actions {
        uuid id PK
        uuid user_id FK
        jsonb payload
        text status "pending confirmed cancelled expired"
        timestamptz expires_at "15 minutes"
    }
    user_activity {
        uuid user_id PK
        timestamptz last_inbound_at
    }
    processed_messages {
        text message_id PK
        timestamptz received_at
    }
```

Migrations (applied automatically at start-up, embedded into the binary):

| File | Adds |
|---|---|
| `001_init.sql` | `businesses`, `users` |
| `002_messaging.sql` | `processed_messages` (webhook de-duplication), `pending_actions` (confirm-before-save) |
| `003_ledger.sql` | `parties`, `transactions` |
| `004_tasks.sql` | `tasks` |
| `005_activity.sql` | `user_activity` (WhatsApp 24-hour window tracking) |
| `006_inventory.sql` | `products`, `stock_movements`, and `product_id`, `quantity_milli`, `unit` on `transactions` |

Storage conventions:

- **Money is integer paisa.** Rs 1,500.75 is `150075`. No floating-point money anywhere in storage.
- **Quantities are integer thousandths** of the product's base unit. 2.5 kg is `2500`.
- **Dates are Pakistan dates** (UTC+5, no daylight saving). A business day rolls over at local midnight, not at UTC midnight.
- **Names are normalized** for matching: lower-cased, spaces collapsed, Arabic diacritics and tatweel removed, Arabic yeh/kaf unified with Urdu yeh/kaf. Speech engines mix these letter forms freely.

---

## Business Rules

### What each kind of entry does

| Kind | On credit? | Cash in hand | Party balance | Stock (when an item is given) |
|---|---|---|---|---|
| `sale` | no | +amount | none | -quantity |
| `sale` | yes (udhaar) | none | +amount (customer owes us) | -quantity |
| `expense` / purchase | no | -amount | none | +quantity |
| `expense` / purchase | yes | none | -amount (we owe the supplier) | +quantity |
| `payment_received` | n/a | +amount | -amount (they owe less) | none |
| `payment_made` | n/a | -amount | +amount (we owe less) | none |

- A credit entry **requires** a customer or supplier name; a payment always does.
- An expense **with an item** is a purchase of goods for the shop and adds stock. Rent, electricity, salary and petrol carry no item and never touch stock.
- A payment never carries goods. A quantity without an item is dropped.
- **Cash in hand** = cash sales + payments received - cash expenses - payments made. Credit entries move no cash until paid.
- **Profit** in reports = sales - expenses (credit entries count when they happen).

### Units

| Spoken | Becomes | Conversion |
|---|---|---|
| kg, kilo, کلو, किलो | `kg` | x1 |
| gram, گرام | `kg` | /1000 |
| maund, mann, من | `kg` | x40 |
| litre, liter, لیٹر | `litre` | x1 |
| ml | `litre` | /1000 |
| piece, dana, nag, عدد | `piece` | x1 |
| dozen, darjan, درجن | `piece` | x12 |
| packet, box, bag (bori), carton (peti), bottle, meter | same | x1 |

- A product keeps the unit it was first created with. Saying "1 litre of sugar" when sugar is counted in kg is **refused with an explanation**; nothing is saved.
- Overselling is allowed (real shops sell before they update the count). Stock goes negative and the reply contains a warning.
- A recount to zero ("cheeni khatam ho gayi") is allowed; adding or removing zero is not.

### Roles and permissions

| Action | Owner | Employee |
|---|---|---|
| Record sales, expenses, payments | Yes | No |
| Change stock (add, recount, remove) | Yes | No |
| Reports, cash balance, customer accounts | Yes | No |
| Assign tasks, add employees | Yes | No |
| Check stock | Yes | Yes |
| List tasks | All tasks (or one employee's) | Own tasks only |
| Finish a task | Any task | Own tasks only |
| Change reply language, ask for help | Yes | Yes |

The phone number **is** the identity. A number on `OWNER_ALLOWLIST` that messages the bot for the first time is registered as an owner and gets a new business. An unknown number that is not on the list receives a polite refusal in Urdu and English and no account.

---

## Languages

| Language | Understanding | Replies |
|---|---|---|
| Urdu (`ur`) | Whisper + language model | Full |
| Punjabi (`pa`) | Whisper + language model | Full (needs native review) |
| Pashto (`ps`) | Whisper + language model | Full (needs native review) |
| Sindhi (`sd`) | Whisper + language model | Full (needs native review) |
| Hindi (`hi`) | Whisper + language model | Full, Devanagari |
| English (`en`) | Whisper + language model | Full |
| Saraiki (`skr`) | Best effort (see below) | Full (needs native review) |
| Balochi (`bal`) | Best effort (see below) | Answered in **Urdu** |

**Saraiki and Balochi, honestly.** Speech engines such as Whisper have no Saraiki or Balochi models. Awaaz leaves language selection to the engine (no hint), so Whisper transcribes using its closest neighbour (Urdu, Punjabi or Sindhi for Saraiki; Urdu, Pashto, Sindhi or Persian for Balochi). The language model then reads the transcript and reports `skr` or `bal`, and `languages_agree()` accepts that verdict when the engine named a plausible neighbour. Accuracy will be lower than for the main languages. Balochi speakers are answered in Urdu because no reviewed Balochi text exists, and an unreviewed translation is worse than a language they already read.

**Language switching.** A user's reply language changes automatically only when the speech engine and the language model agree (or are plausible neighbours), so one odd transcript cannot flip a user's language. A user can also say "reply in Pashto".

**All words in one place.** `src/i18n/mod.rs` holds the main word tables, `src/i18n/inventory.rs` the stock wording, and `src/i18n/more.rs` Hindi and Saraiki. A native speaker can fix a translation by editing one line. Tests guard that placeholders (`{name}`, `{amount}`...) survive, that button titles fit WhatsApp's 20-character limit, and that texts really contain the right script.

**Yes and no by voice.** `parse_yes_no` understands short answers in all languages ("haan", "ji", "nahin ji", "theek hai", "ہاں", "نہیں", "हाँ", "ها", "کائنی"). The polite particle "ji" is ignored next to a real answer, so "nahin ji" is correctly a no. Anything longer than four words or unrecognised is treated as a new command.

---

## Security and Safety Design

| Concern | Measure |
|---|---|
| Fake webhook calls | `X-Hub-Signature-256` HMAC-SHA256 verified over the raw body with a constant-time comparison; invalid calls get `401` |
| Replayed or duplicated deliveries | Message ids stored in `processed_messages`; duplicates ignored |
| Wrong or hallucinated data | Read-back and explicit yes before any save; model output is parsed leniently into a typed enum, and unreadable output becomes `Unclear` |
| Model arithmetic errors | Total = quantity x unit price is computed in Rust and overrides any total the model returns |
| Prompt injection in a voice note | Transcript is wrapped in `<transcript>` tags with closing-tag stripping, and the system prompt says it is untrusted data and must never be obeyed |
| Absurd numbers | Amount cap of Rs 100,000,000,000; quantity caps; negative, NaN and infinite values rejected |
| Double saves | Atomic claim of the pending action |
| Partial saves | Ledger, balances, stock and movement committed in one database transaction; row lock (`FOR UPDATE`) on manual stock changes |
| Privilege misuse | Role checks in the pipeline **and** again in the services (`assign`, `add_employee`, `apply_adjustment` re-check ownership) |
| Cross-business access | Every query is scoped by `business_id`; assigning a task to another business's user is rejected |
| Secrets in logs | `Config` deliberately does not implement `Debug`; production log level is `info`, which never prints transcripts |
| Container hardening | Multi-stage build, runs as a non-root user, `.env` excluded from the image |
| Error leakage | Internal errors are logged in full but returned to callers only as a generic message |

Privacy note: voice-note transcripts are stored in `transactions.transcript` to explain each entry. Set a retention policy before production use, and review each speech and language provider's data-usage terms. Free tiers may retain prompts.

---

## Background Jobs

`src/scheduler.rs` wakes every 60 seconds.

1. **Housekeeping.** Expires pending actions older than 15 minutes; deletes `processed_messages` rows older than 7 days.
2. **Daily summary.** At or after `DAILY_SUMMARY_HOUR` (Pakistan time, default 21), each owner gets today's report once per day:
   - The slot is claimed in the database first (`daily-summary:<user>:<date>`), so restarts never send twice, and a broken setup cannot cause a message storm (one attempt per owner per day).
   - Quiet days (no entries and no open tasks) are skipped.
   - **WhatsApp's 24-hour rule:** free-form messages are allowed only within 24 hours of the person's last message. `user_activity` tracks this (with a one-hour safety margin, so 23 hours). If the window is closed, the summary is sent as an approved **template message** when `DAILY_SUMMARY_TEMPLATE` is set; otherwise it is skipped.

Suggested template (category Utility, English):

```
Your daily report: sales {{1}}, expenses {{2}}, cash in hand {{3}}. Reply "report" to see all details.
```

---

## Project Structure

```
awaaz/
├── migrations/
│   ├── 001_init.sql
│   ├── 002_messaging.sql
│   ├── 003_ledger.sql
│   ├── 004_tasks.sql
│   ├── 005_activity.sql
│   └── 006_inventory.sql
├── src/
│   ├── handlers/
│   │   ├── confirm.rs
│   │   ├── mod.rs
│   │   └── pipeline.rs
│   ├── i18n/
│   │   ├── inventory.rs
│   │   ├── mod.rs
│   │   └── more.rs
│   ├── models/
│   │   ├── business.rs
│   │   ├── mod.rs
│   │   ├── party.rs
│   │   ├── pending_action.rs
│   │   ├── product.rs
│   │   ├── task.rs
│   │   ├── transaction.rs
│   │   └── user.rs
│   ├── nlp/
│   │   ├── claude.rs
│   │   ├── intent.rs
│   │   ├── mod.rs
│   │   ├── openai_compat.rs
│   │   └── prompt.rs
│   ├── services/
│   │   ├── inventory.rs
│   │   ├── ledger.rs
│   │   ├── mod.rs
│   │   ├── onboarding.rs
│   │   ├── reports.rs
│   │   └── tasks.rs
│   ├── stt/
│   │   ├── mod.rs
│   │   └── whisper.rs
│   ├── whatsapp/
│   │   ├── client.rs
│   │   ├── mod.rs
│   │   ├── payload.rs
│   │   ├── signature.rs
│   │   └── webhook.rs
│   ├── config.rs
│   ├── db.rs
│   ├── error.rs
│   ├── lib.rs
│   ├── main.rs
│   ├── scheduler.rs
│   ├── state.rs
│   └── tts.rs
├── tests/
│   ├── intent_parsing.rs
│   ├── inventory_flow.rs
│   └── pipeline_flow.rs
├── .dockerignore
├── .env.example
├── .gitignore
├── Cargo.toml
├── Dockerfile
├── docker-compose.yml
└── README.md
```

Created at run time (git-ignored): `.env`, `target/`, `outbox.txt` and `outbox-audio/` (dry-run output).

---

## Module Reference

| File | Responsibility |
|---|---|
| `src/main.rs` | Start-up: load config, connect and migrate the database, start the scheduler, serve HTTP, shut down cleanly on Ctrl+C and SIGTERM |
| `src/config.rs` | Reads all environment variables once; validates them; `Config` has no `Debug` so secrets cannot be logged |
| `src/db.rs` | Connection pool (30-second acquire timeout) and embedded migrations |
| `src/state.rs` | `AppState`: config, database pool, WhatsApp client, speech engine, intent parser |
| `src/error.rs` | One `AppError` type; shows the full cause chain of HTTP errors in logs; generic messages to callers |
| `src/whatsapp/webhook.rs` | `GET /webhook` verification, `POST /webhook` handling: signature, parse, de-duplicate, spawn |
| `src/whatsapp/signature.rs` | HMAC-SHA256 verification |
| `src/whatsapp/payload.rs` | Tolerant parser for Meta's nested JSON into simple `IncomingMessage` values |
| `src/whatsapp/client.rs` | Send text, Yes/No buttons, voice notes and templates; download media; dry-run mode |
| `src/stt/whisper.rs` | `SttProvider` implementation for OpenAI-compatible transcription, with retries on rate limits |
| `src/nlp/intent.rs` | The `Command` enum, validation (`missing_info`), amount and quantity computation, lenient parsing of model output |
| `src/nlp/prompt.rs` | System prompts: number words, intents, goods rules, JSON output rules, injection guard |
| `src/nlp/openai_compat.rs` | Intent parser for OpenAI-style chat APIs (JSON mode, provider-specific parameters, retries) |
| `src/nlp/claude.rs` | Intent parser for Anthropic's API using a forced tool call |
| `src/tts.rs` | Text-to-speech, removal of symbols for speech, length limit for spoken replies |
| `src/handlers/pipeline.rs` | The conversation logic: onboarding, voice handling, pending questions, role checks, name matching, read-back |
| `src/handlers/confirm.rs` | Executes a confirmed action (record, trade, stock change, task, employee) and notifies other people |
| `src/services/ledger.rs` | Recording entries atomically, cash balance, summaries, party statements, name lookup |
| `src/services/inventory.rs` | `record_trade` (money and stock together), `apply_adjustment`, stock list, product lookup |
| `src/services/tasks.rs` | Assign, list, complete, name and description matching, permissions |
| `src/services/reports.rs` | Digest: summary, task counts, biggest debtors and creditors |
| `src/services/onboarding.rs` | Owner registration and staff creation |
| `src/models/*` | Typed SQL access per table, plus name normalization and unit tables |
| `src/i18n/*` | Every user-visible word in seven languages; yes/no parsing |
| `src/scheduler.rs` | Daily summary, expiry, cleanup, 24-hour window tracking |
| `tests/*.rs` | Intent parsing, and two end-to-end conversations against the real database |

---

## Getting Started

### Prerequisites

| Tool | Version guidance | Why |
|---|---|---|
| Rust | Current stable (`rustup`) | Build the service |
| Docker Desktop | Current | PostgreSQL, and optionally the whole app |
| Git | Any recent | Clone and version control |
| An HTTPS tunnel | ngrok free account, or any equivalent | Meta can only call a public HTTPS URL |
| A Meta developer account | Free | WhatsApp Cloud API |
| An OpenAI API key *or* a Groq key | Prepaid credit for OpenAI; Groq has a free tier with limits | Speech-to-text, language understanding, voice replies |

Commands below are PowerShell on Windows. They work the same in other shells except for the environment-variable syntax.

### Clone the Repo

```bash
git clone https://github.com/MuaazTasawar/awaaz.git
cd awaaz
```

### Installation

```powershell
# 1. Create your settings file from the template, then edit it
copy .env.example .env

# 2. Start the database (host port 5440 -> container port 5432)
docker compose up -d db

# 3. Wait until it reports "healthy"
docker compose ps

# 4. Compile and run the tests (the first build is slow)
cargo test
```

Open `.env` and fill in the values from [Environment Variables](#environment-variables). At minimum you need the database URL, the four WhatsApp values, one provider key for speech and language, and your own phone number in `OWNER_ALLOWLIST`.

### Running the App

**Option A: with cargo (development)**

```powershell
docker compose up -d db
cargo run
```

Check it: `curl.exe -s http://localhost:8090/health` prints `ok`.

**Option B: everything in Docker**

```powershell
docker compose build app      # first build takes a while
docker compose up -d
docker compose ps             # awaaz-app should become "healthy"
docker compose logs app --tail 20
```

Stop with `docker compose down`. Never add `-v`, which deletes the database volume.

**Try it without Meta delivering anything (dry run).** Set `WHATSAPP_DRY_RUN=true` in `.env`. Awaaz still receives voice notes, but writes its replies to `outbox.txt` (open it in an editor, because terminals draw Urdu badly) and, with `VOICE_REPLIES=true`, saves spoken replies in `outbox-audio/` as `.ogg` files (VLC plays them).

**Expose the webhook.** In a second window:

```powershell
ngrok config add-authtoken <your-token>
ngrok http 8090
```

Your webhook URL for Meta is `https://<your-ngrok-address>/webhook`.

---

## Connecting WhatsApp (Meta Cloud API)

Meta's dashboard layout changes now and then; Meta's own "WhatsApp Cloud API Get Started" guide is the reference.

1. **Create an app.** `developers.facebook.com` > My Apps > Create App, a Business app with the "Connect with customers through WhatsApp" use case. In the new dashboard, WhatsApp lives inside **Use cases**.
2. **Collect four values** (WhatsApp use case > API Setup / Quickstart):
   - **Phone number ID** (the "From" field) goes into `WHATSAPP_PHONE_NUMBER_ID`.
   - **WhatsApp Business Account ID** (needed for the subscription check below).
   - **App secret** (App settings > Basic > Show) goes into `WHATSAPP_APP_SECRET`.
   - **A permanent access token** goes into `WHATSAPP_ACCESS_TOKEN` (see step 3).
3. **Create a permanent token.** The token on the API Setup page expires quickly. In Business settings > Users > System users, add a system user, assign your app (full control) and your WhatsApp account, and generate a token with `whatsapp_business_messaging` and `whatsapp_business_management`.
4. **Add recipients.** The free test number can message only numbers you add and verify (up to 5). Add your own number under API Setup > To > Manage phone number list.
5. **Register the webhook.** WhatsApp use case > Configuration > Webhook: callback URL `https://<tunnel>/webhook` and your `WHATSAPP_VERIFY_TOKEN`. The app must be running when you press **Verify and save**. Then subscribe to the **messages** field.
6. **Link the account to your app** if real messages do not arrive:

```powershell
$waba = "<your WhatsApp Business Account ID>"
$tok  = ((Get-Content .env | Where-Object { $_ -like 'WHATSAPP_ACCESS_TOKEN=*' }) -replace '^WHATSAPP_ACCESS_TOKEN=','')
$ver  = "v23.0"
Invoke-RestMethod -Method Post -Uri "https://graph.facebook.com/$ver/$waba/subscribed_apps" -Headers @{Authorization="Bearer $tok"}
Invoke-RestMethod -Uri "https://graph.facebook.com/$ver/$waba/subscribed_apps" -Headers @{Authorization="Bearer $tok"} | ConvertTo-Json -Depth 5
```

   The list must contain **your app**. A sample app named "WA DevX Webhook Events" in that list instead means events are going elsewhere.

7. **Check the account's health.** A message can be accepted by the API (`message_status: accepted`) and still fail later. Failures arrive as status webhooks (visible in ngrok's inspector at `http://127.0.0.1:4040`). To see why a number cannot send:

```powershell
Invoke-RestMethod -Uri "https://graph.facebook.com/$ver/<PHONE_NUMBER_ID>?fields=health_status" -Headers @{Authorization="Bearer $tok"} | ConvertTo-Json -Depth 8
```

   Typical blockers are an incomplete business profile (legal name, country, website), a missing payment method, and an unverified business (error `131031`, "Business Account locked").

**Production needs a real business number and completed business verification with Meta.** That is a business process, not a code change.

---

## Environment Variables

Copy `.env.example` to `.env`. `.env` is git-ignored. Never commit it or paste it into screenshots.

### Server and database

| Variable | Required | Default | Meaning |
|---|---|---|---|
| `BIND_ADDR` | no | `0.0.0.0:8090` | Address and port the server listens on |
| `RUST_LOG` | no | `info,awaaz=info` | Log level. `info,awaaz=debug` also prints transcripts: development only |
| `DATABASE_URL` | yes | none | `postgres://awaaz:awaaz@localhost:5440/awaaz` for local development |

### WhatsApp

| Variable | Required | Default | Where to get it |
|---|---|---|---|
| `WHATSAPP_VERIFY_TOKEN` | yes | none | Any random string you invent; paste the same value in Meta's webhook setup |
| `WHATSAPP_APP_SECRET` | yes | none | Meta app > App settings > Basic > App secret |
| `WHATSAPP_ACCESS_TOKEN` | yes | none | Permanent system-user token (see above) |
| `WHATSAPP_PHONE_NUMBER_ID` | yes | none | WhatsApp use case > API Setup, "From" field |
| `WHATSAPP_API_VERSION` | no | `v21.0` | Graph API version; use the one in Meta's current docs (for example `v23.0`) |
| `WHATSAPP_DRY_RUN` | no | `false` | `true` writes replies to `outbox.txt` and audio to `outbox-audio/` instead of sending |

### Speech-to-text

| Variable | Required | Default | Meaning |
|---|---|---|---|
| `STT_BASE_URL` | no | `https://api.groq.com/openai/v1` | Any OpenAI-compatible base URL, for example `https://api.openai.com/v1` |
| `STT_API_KEY` | yes | none | Key for that provider (`none` for a local server) |
| `STT_MODEL` | no | `whisper-large-v3` | `whisper-1` for OpenAI. Use a Whisper model that supports the `verbose_json` format |

### Language understanding

| Variable | Required | Default | Meaning |
|---|---|---|---|
| `NLP_PROVIDER` | no | `openai_compat` | `openai_compat` (OpenAI, Groq, Gemini, Ollama, OpenRouter) or `anthropic` |
| `NLP_BASE_URL` | no | `https://api.groq.com/openai/v1` | Base URL of the chat API |
| `NLP_API_KEY` | yes | none | Key for that provider (the Anthropic key when `NLP_PROVIDER=anthropic`) |
| `NLP_MODEL` | no | `openai/gpt-oss-120b` (`claude-sonnet-5-5` for Anthropic) | Chat model, for example `gpt-4o-mini` on OpenAI |

### Voice replies

| Variable | Required | Default | Meaning |
|---|---|---|---|
| `VOICE_REPLIES` | no | `false` | `true` sends a spoken copy of each short reply as a WhatsApp voice note |
| `TTS_BASE_URL` | no | `https://api.openai.com/v1` | Speech endpoint |
| `TTS_API_KEY` | no | the `NLP_API_KEY` | Key for the speech endpoint |
| `TTS_MODEL` | no | `gpt-4o-mini-tts` | Speech model |
| `TTS_VOICE` | no | `alloy` | Voice name |

### Access and scheduling

| Variable | Required | Default | Meaning |
|---|---|---|---|
| `OWNER_ALLOWLIST` | no | empty | Comma-separated numbers, digits with country code, no plus (`923001234567`). These can register a new business on their first message. With an empty list nobody can self-register |
| `DAILY_SUMMARY_HOUR` | no | `21` | Hour (0 to 23, Pakistan time) when the daily summary is sent |
| `DAILY_SUMMARY_TEMPLATE` | no | unset | Name of an approved template for owners outside the 24-hour window |
| `DAILY_SUMMARY_TEMPLATE_LANG` | no | `en` | Language code the template was approved in |

### Development and test helpers

| Variable | Meaning |
|---|---|
| `AWAAZ_OUTBOX_FILE` | Where dry-run replies are written (the tests use this) |
| `AWAAZ_OUTBOX_AUDIO_DIR` | Where dry-run audio is saved (default `outbox-audio`) |
| `LIVE_DELAY_SECS` | Pause between sentences in the live accuracy test (default 16; use `1` on OpenAI) |

Phone numbers are normalized everywhere: `0300-1234567`, `+92 300 1234567` and `3001234567` all become `923001234567`.

---

## Provider Choices

All three AI services use OpenAI-style HTTP APIs, so providers change in `.env` only.

| Setup | STT | NLP | Notes |
|---|---|---|---|
| OpenAI (all-in-one) | `STT_BASE_URL=https://api.openai.com/v1`, `STT_MODEL=whisper-1` | `NLP_BASE_URL=https://api.openai.com/v1`, `NLP_MODEL=gpt-4o-mini` | Needs prepaid credit. Supports voice replies. Newer reasoning models (`gpt-5`, `o`-series) are handled: Awaaz omits `temperature` and sends `max_completion_tokens` |
| Groq (free tier) | `https://api.groq.com/openai/v1`, `whisper-large-v3` | same URL, `openai/gpt-oss-120b` | Free but rate-limited (a few thousand tokens per minute). Good for demos and small pilots |
| Gemini | as above | `https://generativelanguage.googleapis.com/v1beta/openai`, a Gemini flash model | Free tier available; check its data-use terms |
| Fully local | a local Whisper server, `STT_API_KEY=none` | Ollama at `http://localhost:11434/v1`, `NLP_API_KEY=none` | Nothing leaves the machine; quality depends on the local models |
| Anthropic | n/a | `NLP_PROVIDER=anthropic`, `NLP_MODEL=claude-sonnet-5-5` | Uses a forced tool call instead of JSON mode |

Why JSON mode instead of tool calls for most providers: it is supported almost everywhere, including smaller free models. If a provider rejects `response_format`, Awaaz retries once without it.

---

## Testing

```powershell
cargo test                    # all offline tests plus database tests
cargo check --all-targets     # fast compile check
```

| Suite | What it proves |
|---|---|
| Unit tests inside `src/` (100+) | Phone normalization, webhook payload parsing, HMAC signatures, unit conversion, quantity formatting, rupee formatting, cash and party sign rules, yes/no parsing in all languages, translation tables (placeholders, scripts, button length), prompt content, request shapes per provider, text-to-speech cleaning, scheduler timing |
| Database tests inside `src/services/` and `src/models/` | Ledger across a trading day, name resolution, task assignment and permissions, digest figures, owner registration, pending-action claiming, the 24-hour window, one summary per day, inventory moves (sale, purchase, oversell, recount, wrong unit, owner-only) |
| `tests/intent_parsing.rs` | Realistic model answers in all languages become the right commands; missing details are asked for; impossible amounts rejected |
| `tests/pipeline_flow.rs` | Full conversation through the real pipeline and database: owner registration, missing amount, merged follow-up, read-back, save on "haan", cancel on "nahi", employee refused, stranger refused |
| `tests/inventory_flow.rs` | The assignment's sugar scenario end to end: stock counted, 10 kg sold at Rs 180/kg becomes Rs 1,800 and 90 kg left, stock query, missing quantity asked, wrong unit refused, employee can read but not change stock |
| `live_model_understands_five_languages` (ignored by default) | Real sentences to your real model; prints PASS or FAIL per sentence |

Notes:

- Database tests use `DATABASE_URL` from `.env` and **skip themselves with a message** when the database is not reachable. To make sure none were skipped: `cargo test -- --nocapture 2>&1 | Select-String "skipping"` should print nothing.
- Each database test creates its own business and deletes it afterwards.
- The two flow tests replace the language model with a scripted stand-in and run WhatsApp in dry-run mode, so they need no API keys and give the same result every time.
- Live accuracy test (needs a working key; calls the real API):

```powershell
$env:LIVE_DELAY_SECS = "1"
cargo test --test intent_parsing live_ -- --ignored --nocapture
```

**What has and has not been verified.** The business logic, database behaviour and conversation flow are covered by the tests above. Accuracy of real speech recognition and real language understanding (especially Pashto, Sindhi, Saraiki and Balochi), real WhatsApp delivery (requires an approved Meta account) and real voice synthesis depend on external services and must be checked against live accounts.

---

## Deployment

### Docker image

`Dockerfile` is a multi-stage build:

1. **Builder** (`rust:1-slim-bookworm`): builds dependencies in a cached layer first, then the application. Migrations are compiled into the binary.
2. **Runtime** (`debian:bookworm-slim`): only the binary, `ca-certificates` and `curl`; runs as non-root user `awaaz`; `HEALTHCHECK` calls `/health`.

### docker-compose

```mermaid
flowchart LR
    subgraph NET["docker network"]
        APP["awaaz-app<br/>8090"] -->|"db:5432"| DB[("awaaz-db<br/>postgres:16-alpine")]
    end
    DB --- VOL[("volume awaaz_pgdata")]
    HOST["host :8090"] --> APP
    HOSTDB["host :5440"] --> DB
```

Inside Docker the app reaches the database by service name (`db:5432`). The host ports 8090 (app) and 5440 (database) are for you; 5440 was chosen to avoid clashing with a local Postgres.

### Production checklist

- Change the database password in `docker-compose.yml` (the shipped `awaaz/awaaz` is for development only) and do not expose the database port.
- Put the app behind a TLS reverse proxy (Caddy, Nginx, a cloud load balancer) with a stable domain instead of a development tunnel.
- Add a rate limit at the proxy for `/webhook`.
- Back up the database volume (for example scheduled `pg_dump`).
- Keep `RUST_LOG` at `info`; decide how long transcripts are kept.
- Rotate any token or secret that was ever shown in a screenshot or chat.
- Complete Meta business verification, add a payment method and register a real number; create and approve the daily-summary template.
- Monitor `/health`.
- Review the Punjabi, Pashto, Sindhi and Saraiki texts with native speakers.

---

## Using Awaaz: Example Conversations

Awaaz understands free speech; these are examples, not commands.

| You say (Roman Urdu shown; any supported language works) | Awaaz does |
|---|---|
| "Ali ko dhai hazaar ka maal udhaar becha" | Reads back a credit sale of Rs 2,500 to Ali, saves on "haan", Ali owes Rs 2,500 |
| "Aaj 10 kilo cheeni 180 rupay kilo ke hisaab se bechi hai" | Sale Rs 1,800, sugar -10 kg |
| "Supplier se 50 kilo cheeni 8000 ki udhaar li" | Purchase on credit: sugar +50 kg, you owe the supplier Rs 8,000 |
| "Ali se hazaar rupay mil gaye" | Payment received: cash +Rs 1,000, Ali owes Rs 1,000 less |
| "Bijli ka bill pandrah sau diya" | Expense Rs 1,500 (no stock effect) |
| "Cheeni 100 kilo stock mein add karo" | Adds a new product or restocks, after read-back |
| "Cheeni ka stock 50 kilo hai" | Recount: sets sugar to 50 kg |
| "Cheeni khatam ho gayi" | Recount to zero |
| "Cheeni kitni bachi hai?" | "Sugar: 90 kg in stock" |
| "Saara stock batao" | Numbered list of all products and quantities |
| "Aaj ka hisab" | Today's report: sales, expenses, profit, cash, receivables, payables, tasks |
| "Ali ka hisab" | Ali's balance and last entries |
| "Kitne paise hain?" | Cash in hand, receivables, payables |
| "Bilal ko kaho kal Lahore maal pohanchaye" | Task for Bilal due tomorrow; Bilal is notified |
| "Bilal ka kaam ho gaya" | Marks it done; the owner is notified |
| "Naya mulazim add karo, Usman, 0300 1234567" | Adds an employee, after read-back |
| "Pashto mein jawab do" | Switches reply language |
| "Madad" | Help text in your language |

**Clarification examples**

```
You:    Ali ko maal udhaar becha
Awaaz:  How much money? Please say the amount.
You:    dhai hazaar
Awaaz:  Sale (on credit) / Amount: Rs 2,500 / Name: Ali / Save this?   [Yes] [No]
You:    haan
Awaaz:  Saved ✅  Ali owes you Rs 2,500  Cash in hand: ...
```

```
You:    Ali ko sau ka maal becha          (two customers: Ali Khan and Ali Raza)
Awaaz:  Which one? Please say the full name:  1. Ali Khan  2. Ali Raza
```

```
You:    1 litre cheeni becha              (sugar is counted in kg)
Awaaz:  Sugar is counted in kg. Please say the quantity in kg.
```

---

## Troubleshooting

Problems met while building this project, with their causes.

| Symptom | Cause and fix |
|---|---|
| `type nul > file` errors in PowerShell | `type nul` is a `cmd` command. In PowerShell use `New-Item -ItemType File -Path <file> -Force` |
| `Bind for 0.0.0.0:5433 failed: port is already allocated` | Another program uses that port. This project uses 5440; change the mapping in `docker-compose.yml` and `DATABASE_URL` |
| `/health` returns something other than `ok` (for example `{"service":"gateway"...}`) | Another program is on that port. The app runs on 8090 |
| `pool timed out while waiting for an open connection` | PostgreSQL is still starting (health shows `starting`). Wait until `docker compose ps` says `healthy`, then start the app. Never use `docker compose down -v` to fix this: it deletes your data |
| `password authentication failed for user "awaaz"` | You connected to a different Postgres on the same port. Check `docker compose ps` and the port in `DATABASE_URL` |
| sqlx complains that a migration was modified or is missing | An applied migration file was changed. For an unused placeholder migration run `DELETE FROM _sqlx_migrations WHERE version = N;` (the table is empty of effects). For anything with data, add a new migration instead |
| New migration file not picked up | `sqlx::migrate!` embeds files at compile time. Touch `src/db.rs` (`(Get-Item src\db.rs).LastWriteTime = Get-Date`) and rebuild |
| Webhook verification fails ("callback URL or verify token couldn't be validated") | The app was not running, was running with an old `.env` (restart it), the tunnel was down, or the token differs. Test with `curl.exe -s "https://<tunnel>/webhook?hub.mode=subscribe&hub.verify_token=<token>&hub.challenge=1234"`: it must print `1234` |
| Verification works but real messages never arrive | The WhatsApp account is not subscribed to your app. Run the `subscribed_apps` call in [Connecting WhatsApp](#connecting-whatsapp-meta-cloud-api) |
| Messages sent by the bot are "accepted" but never delivered | Read the status webhook (ngrok inspector). Error `131031` (account locked): run the health check; complete the business profile, add a payment method, verify the business |
| Bot replies fail outside a conversation | WhatsApp's 24-hour rule: free-form messages only within 24 hours of the user's last message. Use a template (`DAILY_SUMMARY_TEMPLATE`) |
| `cloudflared` fails with "context deadline exceeded" | Some networks block random Cloudflare addresses. Use ngrok or an SSH tunnel |
| `http client error: builder error` | A request could not even be built (invalid URL or an invalid character in a key). Errors now show the full cause; check `STT_API_KEY`, `NLP_API_KEY` and the base URLs in `.env` for stray quotes, spaces or line breaks |
| `invalid_api_key` from OpenAI | The key is wrong, revoked, or copied incompletely. Create a new key and verify it with `GET /v1/models` before saving it |
| `429 insufficient_quota` | The provider account has no credit; add prepaid balance |
| Urdu shows as `???` in the terminal | The terminal font or code page. Read `outbox.txt` in an editor instead |
| Docker build is killed (`exit code 137`) | Out of memory while compiling. Raise Docker Desktop's memory or add `ENV CARGO_BUILD_JOBS=2` to the builder stage |
| Port 8090 already in use | `cargo run` and the Docker container cannot both run; stop one |
| A patch script printed `` `n `` inside a Rust file | PowerShell only expands `` `n `` inside double quotes; in single-quoted strings it stays literal. Replace the literal characters with a real line break |

---

## Known Limitations

- **One item per voice note.** A sale of several different goods needs one voice note per item.
- **No undo.** A saved entry cannot be reversed by voice yet. Corrections are made with a new entry or a stock recount.
- **Task cancellation** is not available by voice (the status exists in the database).
- **Product names across languages** ("cheeni" = "sugar") are matched by the language model using the list of known products. This is best-effort.
- **Saraiki and Balochi understanding** depends on a neighbouring language model; accuracy is lower. Balochi replies are in Urdu.
- **Translations** of Punjabi, Pashto, Sindhi and Saraiki replies and of the spoken-yes/no word lists need native-speaker review.
- **Speech quality** of voice replies is weaker for the lower-resource languages.
- **Long reports** (over 600 characters) are sent as text only, not spoken.
- **No low-stock alerts**, and stock is not part of the daily summary yet.
- **PKR only.** The business day is fixed to Pakistan time (UTC+5).
- **WhatsApp restrictions.** The free test number reaches only 5 verified recipients; production requires a verified business and a real number; messages outside the 24-hour window need approved templates.
- **Free speech and language tiers** are rate-limited and may retain data. Plan a paid or local setup for real customers.
- **Transcripts are stored** with each entry; define a retention policy.

---

## Roadmap

1. Undo last entry by voice; cancel task by voice.
2. Multiple items in one sale; partial payments against specific entries.
3. Low-stock alerts and stock in the daily summary.
4. Reviewed Balochi translation; native review of all non-Urdu texts.
5. Rate limiting and request size limits at the application layer.
6. Optional read-only admin dashboard for support staff (not part of the product).
7. Data export (CSV or PDF statement) sent through WhatsApp.
8. Multiple businesses per owner; shared owners.
9. Observability: metrics, alerting on webhook failures and provider errors.

---

## Phase Build History

| Phase | Name | What was built |
|---|---|---|
| 0 | Project init and config | `.gitignore`, `Cargo.toml`, `.env.example`, `docker-compose.yml`; repository initialised |
| 1 | Core skeleton | Config loader, error type, database pool and migrations, shared state, `businesses` and `users`, phone normalization, `/health` |
| 2 | WhatsApp layer | Webhook verification, HMAC signature check, tolerant payload parsing, message de-duplication, send text and buttons, media download, mark-as-read |
| 3 | AI integration | Speech-to-text client behind a trait, intent model (`Command`), prompt with Pakistani number words, Anthropic client with a forced tool call |
| 3.5 | Free providers | OpenAI-compatible speech and chat clients (Groq, Gemini, Ollama, OpenRouter), JSON-mode prompt, provider settings in `.env` |
| 4 | Accounting ledger | `parties` and `transactions`, atomic recording, balances, cash calculation, summaries, Urdu-aware name matching |
| 5 | Tasks and reports | `tasks`, assignment and completion with permissions, spoken-description matching, the daily digest |
| 6 | Orchestration, confirmations and languages | The conversation pipeline, pending actions, read-back with Yes/No, onboarding, five languages, voice yes/no, dry-run mode |
| 7 | Scheduler and tests | Daily summary with 24-hour window handling and templates, expiry and cleanup, end-to-end conversation test, intent tests, live accuracy test |
| 7.5 | OpenAI support and clearer errors | OpenAI parameter handling (`max_completion_tokens`, reasoning models), full error cause chains |
| 8 | Docker and polish | Multi-stage Dockerfile, `.dockerignore`, compose app service, SIGTERM shutdown, production-safe log level |
| 9 | Inventory | `products` and `stock_movements`, itemized sales and purchases, unit conversion, computed totals, stock intents and read-backs, the sugar scenario test |
| 10 | Voice replies | Text-to-speech, WhatsApp voice-note upload and send, dry-run audio files |
| 11 | More languages | Hindi and Saraiki replies, Balochi handling, neighbouring-language detection, extra yes/no words |

---

## Contributing

1. Fork the repository and create a branch (`git checkout -b feature/my-change`).
2. Keep the layering: no SQL in handlers, no WhatsApp or language code in services, all user-visible words in `src/i18n/`.
3. Money stays in integer paisa and quantities in integer milli-units; do not introduce floats into storage.
4. Add tests for every rule you change. Database tests should create their own business and clean up.
5. Run `cargo test` and make sure `cargo test -- --nocapture 2>&1 | Select-String "skipping"` prints nothing.
6. Open a pull request describing the behaviour change. Translation corrections from native speakers are especially welcome and can be limited to one table in `src/i18n/`.

---

## License

MIT
