# Software Requirements Specification: Runway

| | |
|---|---|
| **Product** | Runway (working name, chosen 2026-12-06) |
| **Document** | Software Requirements Specification (SRS) |
| **Version** | 1.1 |
| **Date** | 2026-12-06 |
| **Status** | Draft for review |

## Revision history

| Date | Version | Description | Author |
|---|---|---|---|
| 2026-12-06 | 1.0 | First version: describes what exists after the Rust rewrite (`cd61b96`), the product vision, proposed features, wireframes and a release plan. | Lucas Pierru (with Claude) |
| 2026-12-06 | 1.1 | Decisions on open questions 1 to 6: public R1, paid subscription, working name Runway, DigitalOcean (Toronto), phone number removed, balances only for investment accounts. Adds subscription and billing (FIN-UC-26, FIN-FR-80 to FIN-FR-86, FIN-NFR-38, FIN-DC-09). French interface becomes a Must. Database migrations and the deployment pipeline (`docs/DEPLOYMENT.md`). | Lucas Pierru (with Claude) |

## How to read this document

Every use case and requirement carries a **status** and, for requirements, a **priority** and a **target release**:

| Status | Meaning |
|---|---|
| ✅ | Implemented and working today |
| 🟡 | Partly implemented: the requirement text says what is missing |
| 🔲 | Planned: not built yet |

**Priority** uses MoSCoW: **Must** (the release can't ship without it), **Should** (important, can slip one release), **Could** (nice to have). **Release** is one of R1, R2 or R3, defined in [section 11](#11-release-plan).

When a requirement ships, update its status here in the same commit. This keeps the document the single answer to "what does the app do, and what's next?".

## Table of contents

1. [Introduction](#1-introduction)
2. [Use-case model overview](#2-use-case-model-overview)
3. [Actors](#3-actors)
4. [Requirements](#4-requirements)
5. [User documentation and help](#5-user-documentation-and-help)
6. [Design constraints](#6-design-constraints)
7. [Interfaces](#7-interfaces)
8. [Licensing requirements](#8-licensing-requirements)
9. [Legal, copyright and other notices](#9-legal-copyright-and-other-notices)
10. [Applicable standards](#10-applicable-standards)
11. [Release plan](#11-release-plan)
12. [Open questions](#12-open-questions)
- [Appendix A: Use-case specifications](#appendix-a-use-case-specifications)
- [Appendix B: Traceability matrix](#appendix-b-traceability-matrix)
- [Appendix C: Models](#appendix-c-models)
- [Appendix D: Known issues in the current code](#appendix-d-known-issues-in-the-current-code)

---

## 1. Introduction

### 1.1 Purpose

This document specifies, completely and verifiably, the behaviour of Runway: a personal finance web application that imports a person's bank data, helps them budget, and projects their long-term wealth. It describes the use cases, the actors, the functional and non-functional requirements, the design constraints and the interfaces. It is the shared reference for deciding what to build next and for checking that what was built is right.

### 1.2 Scope

Runway is a web application, usable on desktop and mobile browsers, for one person managing their own money. It:

- **imports** bank accounts, balances and transactions through Plaid, or works from entries the user types;
- **categorizes** transactions and leaves out transfers between the user's own accounts;
- **budgets** with named plans compared against real spending each month;
- **projects** savings and investment growth over the years, up to a financial-independence target.

It is sold as a **subscription**, to the public, in Canada.

It does **not** move money, give investment advice, file taxes, or serve businesses (see the non-goals in [1.3](#13-product-vision)).

```mermaid
flowchart LR
    user(["User<br/>(desktop or mobile browser)"])
    subgraph system["Runway"]
        fe["Frontend<br/>SvelteKit"]
        be["Backend API<br/>Rust (axum)"]
        db[("PostgreSQL")]
        fe -->|"REST /v1, JSON, cookies"| be
        be --> db
    end
    plaid["Plaid<br/>(bank data aggregator)"]
    banks["Banks and card issuers"]
    smtp["Email provider<br/>(SMTP)"]
    stripe["Stripe<br/>(subscription payments)"]
    user -->|HTTPS| fe
    user -.->|"Plaid Link: bank sign-in"| plaid
    be -->|"link token, token exchange,<br/>transactions sync, balances"| plaid
    plaid -.->|"webhooks (planned)"| be
    plaid --- banks
    be -->|"sign-in codes,<br/>notifications (planned)"| smtp
    smtp -.-> user
    user -.->|"Checkout, customer portal"| stripe
    be -->|"customers, sessions"| stripe
    stripe -->|"webhooks"| be
```
*Figure 1: Context diagram. Dotted arrows are interactions that don't go through the backend, or are planned.*

- **User:** signs in, connects banks, reviews and categorizes transactions, manages budgets, goals and projection settings.
- **Plaid:** authenticates the user at their bank (in Plaid Link, never in the app) and returns accounts, balances and transactions. The backend keeps only an encrypted access token per connected bank.
- **Email provider:** delivers sign-in codes, and later notifications. Without SMTP settings, codes are printed to the backend console (development only).
- **Stripe:** takes subscription payments on its own pages (Checkout, customer portal) and tells the backend about subscription changes through webhooks. Card numbers never reach the app.

### 1.3 Product vision

> **Know where your money went, decide where it should go, and see where it will take you.**

Most budgeting apps answer only one of three questions. Trackers show the past. Spreadsheets plan the future but go stale because nobody types every purchase. Retirement calculators ignore what you actually spend. Runway connects the three in one loop, built on real bank data:

```mermaid
flowchart LR
    T["<b>Track</b><br/>Where did my money go?<br/>bank sync, categories"]
    P["<b>Plan</b><br/>Where should it go?<br/>budgets, goals"]
    J["<b>Project</b><br/>Where will it take me?<br/>net worth, FI target"]
    R["<b>Review</b><br/>monthly, 10 minutes"]
    T --> P --> J --> R --> T
```
*Figure 2: The product loop. The monthly review is the habit that makes the loop turn.*

**Target user.** A salaried person in Canada (primarily Québec), 22 to 40, comfortable with apps. They have one to three banks and a credit card, save regularly, and want to know when they can reach financial independence. Secondary user: someone whose bank isn't supported, who uses manual entries only.

**Principles**

1. **Real data first.** Bank sync is the main source; manual entries fill gaps. The user should never have to type what the bank already knows.
2. **Every number is explainable.** Any total can be opened to show the transactions or entries behind it.
3. **Less work every month.** Each correction the user makes (a category, a transfer) should teach the app, so the next month needs fewer.
4. **Private by design.** No ads, no data sale, no third-party tracking. Export or delete everything at any time.
5. **One screen, one question.** Overview: how is this month going? Budget: am I on plan? Projection: when am I free?
6. **Not financial advice.** Projections show the consequences of the user's own assumptions; they never recommend products.

**Non-goals** (out of scope for every release in this document): payments or money transfers; trading or investment advice; tax filing; shared or household accounts; business bookkeeping; storing bank credentials.

**Success measures**

- A month of transactions can be categorized in under 5 minutes, and under 5% of transactions need manual categorizing after the first two months.
- A first budget can be created from real history in under 2 minutes.
- The monthly review takes under 10 minutes.
- The user opens the app at least once a week (measured on the operator's own use while the app has one user).

### 1.4 References

| ID | Reference |
|---|---|
| FIN-REF-01 | `README.md` and `CLAUDE.md` in this repository: setup, commands, architecture and conventions. |
| FIN-REF-02 | `apps/backend/AUDIT.md`: security and quality audit of the backend (items 1 to 15). |
| FIN-REF-03 | `apps/backend/src/models.rs`: the API contract; `packages/shared-types/src/index.ts` is generated from it. |
| FIN-REF-04 | `apps/backend/migrations/`: the database schema, as numbered migrations. |
| FIN-REF-05 | Plaid API documentation: Link, `/transactions/sync`, `/accounts/balance/get`, `/item/remove`, webhooks, Link update mode. |
| FIN-REF-06 | ISO/IEC 25010, Systems and software Quality Requirements and Evaluation (SQuaRE): product quality model. |
| FIN-REF-07 | Act respecting the protection of personal information in the private sector (Québec, as amended by Law 25) and PIPEDA (Canada). |
| FIN-REF-08 | WCAG 2.1, OWASP ASVS 4.0. |
| FIN-REF-09 | Document SRS – Programme Pas+, version 2.1 (ÉTS, MGL801, 2025): the structure this document follows. |
| FIN-REF-10 | `docs/DEPLOYMENT.md`: environments, CI/CD, deployment, rollback and first-time hosting setup. |
| FIN-REF-11 | Stripe documentation: Checkout, Billing (subscriptions, trials, Smart Retries), customer portal, webhooks, Stripe Tax. |

### 1.5 Assumptions and dependencies

| ID | Assumption or dependency |
|---|---|
| FIN-AD-01 | The user's banks are supported by Plaid in Canada or the United States. |
| FIN-AD-02 | Plaid production access is granted, and the subscription price covers its monthly cost per connected bank for a typical user (3 or 4 banks). |
| FIN-AD-03 | An email provider delivers sign-in codes within one minute. |
| FIN-AD-04 | Each user works in a single currency (CAD or USD) in R1 and R2. |
| FIN-AD-05 | Hosting is DigitalOcean in the Toronto region: App Platform for the frontend and backend, Managed PostgreSQL 16 with automatic backups. |
| FIN-AD-06 | Stripe is available for a Canadian business, and computes GST/HST and QST with Stripe Tax. |

### 1.6 Definitions

| Term | Definition |
|---|---|
| **Bank connection** (Plaid *item*) | One sign-in at one institution. It can expose several accounts. |
| **Plaid Link** | Plaid's sign-in window, opened by the frontend. The bank password is typed there, never in the app. |
| **Sync cursor** | Plaid's bookmark: each sync returns only what was added, modified or removed since the last one. |
| **Transfer** | Money moving between the user's own accounts (credit card payment, chequing to savings). It is neither income nor expense. |
| **Internal** | A flag the user sets to mark a transaction as a transfer when it wasn't detected automatically. |
| **Recurring entry** | A manual income or expense with a frequency (weekly, biweekly, monthly, yearly), such as rent or salary. |
| **Effective cashflow** | The monthly income and expenses the app uses for projections: from the last 30 days of bank transactions when a bank is connected, otherwise from recurring entries. |
| **Budget plan** | A named set of lines, each with a category, an amount and a period. One plan can be the favorite. |
| **Surplus** | Monthly income minus monthly expenses. |
| **Savings rate** | Surplus divided by income. |
| **Net worth** | Assets (account balances, manual assets) minus liabilities (credit cards, loans). |
| **FI target** | The amount at which investment returns could cover expenses. A common rule of thumb is 25 times yearly expenses (the "4% rule"). |
| **Real value** | An amount adjusted for inflation, in today's dollars. |
| **Subscription status** | Where the user's subscription is in Stripe: `trialing`, `active`, `past_due` (a payment failed and is being retried), `canceled` or none. |

---

## 2. Use-case model overview

The use cases are grouped by the product loop: account and privacy, track, plan, project and review. In the diagrams, a dashed border means the use case is planned or partly built.

### 2.1 Account and privacy

```mermaid
flowchart LR
    V["Visitor"]
    U["User"]
    M["Email provider"]
    P["Plaid"]
    UC01(["UC-01 Sign up or sign in<br/>with an email code"])
    UC02(["UC-02 View and edit profile"])
    UC03(["UC-03 Sign out"])
    UC04(["UC-04 Delete account"])
    UC05(["UC-05 Export my data"])
    UC26(["UC-26 Subscribe and manage<br/>my subscription"])
    S["Stripe"]
    V --- UC01
    UC01 --- M
    U --- UC02 & UC03 & UC04 & UC05 & UC26
    UC04 --- P
    UC04 & UC26 --- S
    classDef planned stroke-dasharray: 5 5
    class UC02,UC04,UC05,UC26 planned
```
*Figure 3: Account and privacy use cases.*

| ID | Use case | Status |
|---|---|---|
| FIN-UC-01 | **Sign up or sign in with an email code.** The visitor enters their email (and, the first time, their profile) and signs in with a 6-digit code received by email. | ✅ |
| FIN-UC-02 | **View and edit profile.** The user sees and changes their name, date of birth and email. | 🟡 Profile is collected at sign-up; there is no page to edit it. |
| FIN-UC-03 | **Sign out.** The session ends on this device. | ✅ |
| FIN-UC-04 | **Delete account.** The user permanently deletes their account, bank connections and data. | 🔲 |
| FIN-UC-05 | **Export my data.** The user downloads all their data in standard formats. | 🔲 |
| FIN-UC-26 | **Subscribe and manage my subscription.** The user starts a free trial, subscribes monthly or yearly, changes their plan or card, sees their invoices and cancels. | 🔲 |

### 2.2 Track

```mermaid
flowchart LR
    U["User"]
    P["Plaid"]
    S["Scheduler"]
    UC06(["UC-06 Connect a bank"])
    UC07(["UC-07 Sync bank data"])
    UC08(["UC-08 Reconnect a bank"])
    UC09(["UC-09 Disconnect a bank"])
    UC10(["UC-10 Browse and search<br/>transactions"])
    UC11(["UC-11 Categorize a transaction<br/>and similar ones"])
    UC12(["UC-12 Add a manual transaction"])
    UC13(["UC-13 Manage categorization rules"])
    UC14(["UC-14 Manage my categories"])
    U --- UC06 & UC07 & UC08 & UC09 & UC10 & UC11 & UC12 & UC13 & UC14
    S --- UC07
    UC06 & UC07 & UC08 & UC09 --- P
    classDef planned stroke-dasharray: 5 5
    class UC07,UC08,UC09,UC13,UC14 planned
```
*Figure 4: Track use cases.*

| ID | Use case | Status |
|---|---|---|
| FIN-UC-06 | **Connect a bank.** The user chooses a country, signs in to their bank in Plaid Link, and the accounts and transactions are imported. | ✅ |
| FIN-UC-07 | **Sync bank data.** New, changed and removed transactions and current balances are fetched for every connected bank. | 🟡 On demand only; automatic daily sync and webhooks are planned. |
| FIN-UC-08 | **Reconnect a bank.** When a bank asks the user to sign in again, they do so in Plaid Link without losing data or categories. | 🔲 |
| FIN-UC-09 | **Disconnect a bank.** The connection, its accounts and its synced transactions are removed. | ✅ |
| FIN-UC-10 | **Browse and search transactions.** Filter by month, type, category, amount and text; sort; page through. | ✅ |
| FIN-UC-11 | **Categorize a transaction and similar ones.** Change the category, sub-category, type or transfer flag; optionally apply it to transactions from the same merchant. | ✅ |
| FIN-UC-12 | **Add a manual transaction.** Record cash or anything the bank doesn't show. | ✅ |
| FIN-UC-13 | **Manage categorization rules.** Create rules that categorize future transactions automatically. | 🔲 |
| FIN-UC-14 | **Manage my categories.** Add, rename and hide categories and sub-categories, visible only to me. | 🟡 Categories can be added and are private; rename and hide are planned. |

### 2.3 Plan

```mermaid
flowchart LR
    U["User"]
    UC15(["UC-15 Manage recurring<br/>income and expenses"])
    UC16(["UC-16 Create or edit a budget plan"])
    UC17(["UC-17 Follow the budget<br/>during the month"])
    UC18(["UC-18 Manage savings goals"])
    U --- UC15 & UC16 & UC17 & UC18
    classDef planned stroke-dasharray: 5 5
    class UC18 planned
```
*Figure 5: Plan use cases.*

| ID | Use case | Status |
|---|---|---|
| FIN-UC-15 | **Manage recurring income and expenses.** Add, edit and remove entries such as salary or rent, with their frequency. | ✅ |
| FIN-UC-16 | **Create or edit a budget plan.** Name a plan, add lines per category or sub-category, mark one plan as favorite. | ✅ Creating a plan from past spending is planned. |
| FIN-UC-17 | **Follow the budget during the month.** See spent versus budget per line and how much of the month has passed. | ✅ |
| FIN-UC-18 | **Manage savings goals.** Set a target amount and date, track progress, see the monthly saving needed. | 🟡 Inside budget plans (FIN-FR-45). |

### 2.4 Project

```mermaid
flowchart LR
    U["User"]
    UC19(["UC-19 Set projection assumptions"])
    UC20(["UC-20 Explore the wealth projection"])
    UC21(["UC-21 Track net worth"])
    U --- UC19 & UC20 & UC21
    classDef planned stroke-dasharray: 5 5
    class UC21 planned
```
*Figure 6: Project use cases.*

| ID | Use case | Status |
|---|---|---|
| FIN-UC-19 | **Set projection assumptions.** Return, horizon, starting amount, dividend yield, income and expense growth. | ✅ |
| FIN-UC-20 | **Explore the wealth projection.** See balance per year under three scenarios, in nominal or real dollars, and when the FI target is reached. | ✅ |
| FIN-UC-21 | **Track net worth.** See assets minus liabilities today and over time. | 🔲 |

### 2.5 Review

```mermaid
flowchart LR
    U["User"]
    S["Scheduler"]
    M["Email provider"]
    UC22(["UC-22 View the monthly overview"])
    UC23(["UC-23 Do the monthly review"])
    UC24(["UC-24 Receive notifications"])
    UC25(["UC-25 Personalize the app"])
    U --- UC22 & UC23 & UC24 & UC25
    S --- UC23 & UC24
    UC24 --- M
    classDef planned stroke-dasharray: 5 5
    class UC23,UC24,UC25 planned
```
*Figure 7: Review use cases.*

| ID | Use case | Status |
|---|---|---|
| FIN-UC-22 | **View the monthly overview.** Income, expenses, net, spending by category, daily spending trend, budget status and recent transactions for a chosen month. | ✅ |
| FIN-UC-23 | **Do the monthly review.** A guided, ten-minute review of the month that just ended, finishing with next month's plan. | 🔲 |
| FIN-UC-24 | **Receive notifications.** Emails when a bank needs attention, a budget line is nearly spent, or the monthly review is ready. | 🔲 |
| FIN-UC-25 | **Personalize the app.** Choose a theme and which notifications to receive. | 🟡 Themes exist; notification preferences are planned. |

---

## 3. Actors

| ID | Actor | Description |
|---|---|---|
| FIN-AC-01 | Visitor | A person who isn't signed in. Can only sign up or sign in. |
| FIN-AC-02 | User | A signed-in person. Owns all of their data; nobody else can see it. |
| FIN-AC-03 | Plaid | External service that connects to banks and returns accounts, balances and transactions. Sends webhooks (planned). |
| FIN-AC-04 | Email provider | External SMTP service that delivers sign-in codes and notifications. |
| FIN-AC-05 | Scheduler | The backend's own timer that starts background work: daily syncs, notifications, monthly review preparation (planned). |
| FIN-AC-07 | Stripe | External payment service: takes subscription payments, retries failed ones, hosts the customer portal and sends webhooks. |
| FIN-AC-06 | Operator | The person who runs the service: deploys, monitors, restores backups and answers privacy requests. Has no special screen in the app; works through the server and database. |

*Table 1: Actors.*

---

## 4. Requirements

### 4.1 User stories

**FIN-US-01:** As a new user, I want to sign up with only my email, so that I don't need another password.
*Acceptance criteria:* The code arrives within one minute. It works once, for 10 minutes. After signing in for the first time, I land on onboarding.

**FIN-US-02:** As a user, I want to connect my bank, so that my transactions appear without typing them.
*Acceptance criteria:* After Plaid Link, my accounts and up to 24 months of transactions appear within 60 seconds. Credit card payments and transfers between my accounts don't count as income or expenses.

**FIN-US-03:** As a user, I want my data to refresh by itself, so that it's current whenever I open the app.
*Acceptance criteria:* When I open the app, the last sync is less than 24 hours old, without me pressing anything.

**FIN-US-04:** As a user, I want to be told when a bank connection needs me, so that my data doesn't silently go stale.
*Acceptance criteria:* A banner names the bank and offers "Reconnect". After reconnecting, syncing resumes and my categories are kept. If I enabled it, I also get an email.

**FIN-US-05:** As a user, I want to fix a category once and have similar transactions follow, so that I categorize less every month.
*Acceptance criteria:* "Apply to similar" updates past transactions from the same merchant and offers to save a rule. New transactions matching the rule arrive already categorized.

**FIN-US-06:** As a user, I want to see where my money went this month, so that I can spot problems early.
*Acceptance criteria:* The overview shows income, expenses, net and spending by category. Selecting a category lists its transactions.

**FIN-US-07:** As a user, I want to build a budget from my real spending, so that it's realistic from the start.
*Acceptance criteria:* The app proposes one line per category with my average of the last 3 complete months. I can change any amount before saving. My first plan becomes the favorite.

**FIN-US-08:** As a user, I want to know during the month whether I'm overspending, so that I can adjust before it's too late.
*Acceptance criteria:* Each budget line shows the percentage spent next to the percentage of the month elapsed. I'm alerted at 80% and 100% of a line, if I enabled alerts.

**FIN-US-09:** As a user, I want to save toward specific goals, so that I know whether my plan is enough.
*Acceptance criteria:* Each goal shows its progress, the monthly saving it needs, and whether my current surplus covers all goals together.

**FIN-US-10:** As a user, I want to see my net worth over time, so that I see progress even in months with big expenses.
*Acceptance criteria:* I see today's net worth, its change this month, a history chart, and the breakdown by account and manual asset or debt.

**FIN-US-11:** As a user, I want to know when I could reach financial independence, so that my savings have a purpose.
*Acceptance criteria:* The projection shows the year my target is reached in each scenario, in today's dollars if I choose. The target is suggested from my expenses and saved with my settings.

**FIN-US-12:** As a user, I want a short monthly review, so that keeping my finances in order becomes a habit.
*Acceptance criteria:* The review is available from the first day of the month, takes at most 10 minutes, and ends with next month's budget confirmed.

**FIN-US-13:** As a user, I want to record cash and other spending my bank doesn't show, so that my totals are complete.
*Acceptance criteria:* A manual transaction appears in the month's totals, in the budget and in the transaction list.

**FIN-US-14:** As a user, I want to download my data, so that I can keep it or use it elsewhere.
*Acceptance criteria:* The CSV opens in Excel and Google Sheets with correct accents, dates and amounts. The JSON file contains everything the app stores about me.

**FIN-US-15:** As a user, I want to delete my account, so that the app no longer holds my financial data.
*Acceptance criteria:* After I confirm with a code, every session ends, my banks are disconnected at Plaid, and my data is gone from the database at once and from backups within 30 days.

**FIN-US-17:** As a new user, I want to try the app before paying, so that I know it works with my banks.
*Acceptance criteria:* I can use every feature during the trial without entering a card. Before the trial ends I'm told by email and in the app. Subscribing takes me to a payment page and back in under a minute, and I can cancel at any time from Settings.

**FIN-US-16:** As a user whose bank isn't supported, I want the app to work with manual entries, so that I still get budgets and projections.
*Acceptance criteria:* Every page works with recurring entries and manual transactions alone, and says so when bank data would add more.

### 4.2 Functional requirements

#### 4.2.1 Account and privacy

| ID | Requirement | Priority | Release | Status |
|---|---|---|---|---|
| FIN-FR-01 | The system shall let a visitor create an account with an email address, a name and a date of birth. The email is stored in lower case and must be unique. No phone number is collected. | Must | R1 | ✅ |
| FIN-FR-02 | The system shall sign users in without a password: it emails a 6-digit code that is valid for 10 minutes and can be used once. | Must | R1 | ✅ |
| FIN-FR-03 | After sign-in, the system shall keep the session with a 15-minute access token and a 30-day refresh token. The refresh token is replaced on every use, and a used one is rejected. | Must | R1 | ✅ |
| FIN-FR-04 | Signing out shall revoke the refresh token and clear the session cookies, even when the token is already invalid. | Must | R1 | ✅ |
| FIN-FR-05 | The user shall be able to view and edit their name and date of birth. Changing the email shall require a code sent to the new address. | Should | R2 | 🟡 Read only, through `/v1/auth/me`. |
| FIN-FR-06 | The user shall be able to delete their account. After confirmation with an emailed code, the system removes each bank connection at Plaid (`/item/remove`), deletes all of the user's data and revokes every session. | Must | R1 | 🔲 |
| FIN-FR-07 | The user shall be able to export their data: transactions as CSV, and everything else (profile, categories, rules, recurring entries, budgets, goals, settings) as JSON. | Must | R1 | 🔲 |
| FIN-FR-08 | The user shall be able to sign out of every device at once. | Could | R2 | 🔲 |

#### 4.2.2 Bank connections

| ID | Requirement | Priority | Release | Status |
|---|---|---|---|---|
| FIN-FR-10 | The system shall let the user connect a bank through Plaid Link, after choosing the institution's country. The country is remembered on the device. | Must | R1 | ✅ |
| FIN-FR-11 | The system shall support several banks per user. Each shows its institution name, its accounts (name, last 4 digits, type, current and available balance) and its last sync time. | Must | R1 | ✅ |
| FIN-FR-12 | On request, the system shall sync each bank incrementally with the Plaid cursor: it applies added, modified and removed transactions and refreshes balances. The first sync shall request 24 months of history. | Must | R1 | ✅ For banks connected since this was added; a bank connected earlier keeps 90 days unless it's disconnected and connected again. |
| FIN-FR-13 | Changes the user made to a synced transaction (category, sub-category, type, transfer flag) shall survive later changes to that transaction from the bank. | Must | R1 | ✅ |
| FIN-FR-14 | The system shall sync every connected bank automatically at least once a day, and within 15 minutes of a Plaid `SYNC_UPDATES_AVAILABLE` webhook. | Should | R1 | 🔲 |
| FIN-FR-15 | When a bank needs the user to sign in again (`ITEM_LOGIN_REQUIRED`, `PENDING_EXPIRATION`), the system shall show a banner with a "Reconnect" action that opens Plaid Link in update mode. Other banks keep syncing. | Must | R1 | 🟡 Errors are reported per bank; there is no reconnect action. |
| FIN-FR-16 | Disconnecting a bank shall, after confirmation, revoke it at Plaid (`/item/remove`) and delete its accounts and synced transactions. | Must | R1 | ✅ If Plaid can't revoke it, nothing is deleted and the user can retry. |
| FIN-FR-17 | Sync failures shall be explained in plain language, with what the user can do about them. | Should | R1 | 🟡 |

#### 4.2.3 Transactions and categories

| ID | Requirement | Priority | Release | Status |
|---|---|---|---|---|
| FIN-FR-20 | The system shall list transactions 20 per page (up to 100), filtered by month, type (income or expense), category, sub-category, amount range, text, and whether they count in the income and expense totals (FIN-FR-24), and sorted by date, name or amount. | Must | R1 | ✅ |
| FIN-FR-21 | The user shall be able to create a one-off manual transaction (name, date, amount, type, category) and delete it. | Must | R1 | ✅ |
| FIN-FR-22 | The user shall be able to edit the name, date and amount of a manual transaction. | Should | R2 | 🔲 |
| FIN-FR-23 | The user shall be able to change a transaction's category, sub-category and type. With "apply to similar", the same change applies to the user's transactions whose merchant name is similar (trigram similarity of at least 0.45). | Must | R1 | ✅ |
| FIN-FR-24 | Transfers between the user's own accounts shall be left out of income and expense totals, so no money is counted twice: a payment received on a credit card; a card payment leaving a bank account when it matches a payment on one of the user's connected cards within 7 days (an unmatched one stays an expense, as the only record of that spending); every entry on a loan account (a loan payment counts once, as an expense where the money left); account or savings transfers detected from Plaid's categories; and anything the user marks as internal. The backend decides this once and sends it with each transaction. | Must | R1 | ✅ |
| FIN-FR-25 | The system shall categorize synced transactions automatically from Plaid's personal finance category and the category keywords, except transfers. | Must | R1 | ✅ |
| FIN-FR-26 | The user shall be able to create categorization rules: when the merchant or description contains a text (and, optionally, the amount is in a range or the account matches), set the category, sub-category, type or transfer flag. Rules run on every sync before automatic categorization, can be applied to past transactions, and are offered after "apply to similar". | Should | R2 | 🔲 |
| FIN-FR-27 | The system shall provide a default set of categories to everyone. Categories and sub-categories a user creates shall be visible only to that user, who can rename and hide them. | Must | R1 | 🟡 Created categories are private; rename and hide are planned. |
| FIN-FR-28 | The system shall detect recurring bank transactions by merchant: with at least 2 occurrences, it infers the cadence from the average gap (weekly 5–10 days, biweekly 11–18, monthly 20–40, quarterly 70–110) and shows the count, average amount and last date. | Should | R1 | ✅ |
| FIN-FR-29 | The system shall predict the next date and amount of each recurring expense and list the bills expected in the next 30 days. | Could | R2 | 🔲 |
| FIN-FR-30 | The user shall be able to split a transaction across several categories; the parts must add up to the total. | Could | R3 | 🔲 |
| FIN-FR-31 | The user shall be able to add a note to a transaction; notes are searchable. | Could | R3 | 🔲 |
| FIN-FR-32 | Uncategorized transactions shall be counted on the overview and be selectable as a filter. | Should | R2 | 🔲 |

#### 4.2.4 Planning

| ID | Requirement | Priority | Release | Status |
|---|---|---|---|---|
| FIN-FR-35 | The user shall be able to manage recurring income and expense entries (name, category, amount, frequency: weekly, biweekly, monthly or yearly). Amounts are converted to a monthly figure for totals. | Must | R1 | ✅ |
| FIN-FR-36 | When a bank is connected, the monthly cashflow shall come from the last 30 days of bank transactions, transfers excluded; otherwise from recurring entries. The projection page states which source is in use. | Must | R1 | ✅ |
| FIN-FR-37 | The user shall be able to create several named budget plans. Each line targets a category, a sub-category or nothing, with an amount, a period (weekly, biweekly, monthly, yearly) and a type (income or expense). | Must | R1 | ✅ |
| FIN-FR-38 | The user shall be able to mark one plan as favorite; it is the default on the overview, budget and projection pages. | Must | R1 | ✅ |
| FIN-FR-39 | For a chosen month, the budget page shall show for each line the amount spent, the budget, what remains and its status, next to the percentage of the month elapsed, plus the number of lines over budget. | Must | R1 | ✅ |
| FIN-FR-40 | Spending in categories that no line covers shall appear as an "Everything else" line, so the plan accounts for every dollar. | Should | R2 | 🔲 |
| FIN-FR-41 | The system shall propose a new plan from history: one line per category, set to the average monthly spending of the last 3 complete months, rounded. The user edits it before saving. | Should | R2 | 🔲 |
| FIN-FR-42 | The system shall alert the user when a budget line reaches 80% and 100% of its amount: in the app, and by email if enabled. | Should | R2 | 🔲 |
| FIN-FR-43 | The user shall be able to create savings goals (name, target amount, optional date, amount already saved). Progress comes from manual contributions or a linked account's balance. The system computes the monthly saving each goal needs and compares the total with the current surplus. | Should | R2 | 🟡 Goals are lines of a budget plan (FIN-FR-45): the amount saved is entered by hand, and the monthly saving is computed and taken from the plan's surplus. Linking an account is planned. |
| FIN-FR-45 | A budget plan shall also hold money put aside: **buffer funds** for small costs that can't wait (name, target, amount saved, monthly contribution; the contribution stops at the amount still missing, and once the fund is full) and **savings goals** for a planned purchase (name, price, target month, amount saved; the monthly amount is what's missing divided by the months before the target month, at least one). Both count in the plan's monthly net and in the projection, not in the spending charts, and the amount saved can be updated from the budget page. | Should | R2 | ✅ |
| FIN-FR-44 | The user shall be able to order goals by priority; the projection shows when each is reached. | Could | R3 | 🔲 |

#### 4.2.5 Net worth and projection

| ID | Requirement | Priority | Release | Status |
|---|---|---|---|---|
| FIN-FR-50 | The system shall compute net worth: balances of asset accounts (chequing, savings, investment) minus liabilities (credit cards, loans), plus manual assets minus manual debts. The overview shows it. | Should | R2 | 🔲 |
| FIN-FR-51 | The system shall store a daily snapshot of every balance, to chart net worth over a month, a year or all time. | Should | R2 | 🔲 |
| FIN-FR-52 | The user shall be able to record manual assets and debts (name, kind, value, date of value), such as a car, an RRSP at an unsupported institution or a student loan. | Should | R2 | 🔲 |
| FIN-FR-53 | The system shall save the user's projection assumptions: annual return, horizon in years, starting amount, dividend yield, income growth and expense growth (defaults: 7%, 20, 0, 2%, 2%, 2%), with a reset to defaults. | Must | R1 | ✅ |
| FIN-FR-54 | The system shall project the balance year by year from the monthly surplus, taken from the effective cashflow or from a chosen budget plan, with income and expense growth applied. | Must | R1 | ✅ |
| FIN-FR-55 | The projection shall offer a pessimistic (4%) and an optimistic (10%) scenario that can be turned on, off and edited, and a real-value view adjusted for inflation (3% by default). | Must | R1 | ✅ |
| FIN-FR-56 | The user shall be able to set an FI target, or accept the suggestion of 25 times yearly expenses. The system shows the year it's reached in each scenario and saves the target, scenario returns and inflation with the other assumptions. | Should | R1 | 🟡 Everything is saved; the 25× suggestion is planned. |
| FIN-FR-57 | The user shall be able to take the projection's starting amount from current net worth or from chosen accounts. | Should | R2 | 🔲 |

#### 4.2.6 Overview, review and notifications

| ID | Requirement | Priority | Release | Status |
|---|---|---|---|---|
| FIN-FR-60 | For a chosen month, the overview shall show income, expenses and net; spending by category; daily cumulative spending compared with the previous month; the favorite plan's status; and recent transactions. | Must | R1 | ✅ |
| FIN-FR-61 | Selecting a total or a category anywhere shall open the transaction list filtered to match it. | Should | R2 | 🔲 |
| FIN-FR-62 | From the first day of each month, the system shall offer a guided review of the previous month: (1) categorize what's left, (2) confirm recurring items, (3) budget results, (4) biggest changes compared with the 3-month average, (5) savings rate, goals and net worth change, (6) adjust next month's plan. Completed reviews are recorded. | Should | R2 | 🔲 |
| FIN-FR-63 | The system shall point out notable changes: a category at least 25% above its 3-month average, a new recurring charge, a recurring charge whose amount went up. | Could | R3 | 🔲 |
| FIN-FR-64 | The system shall send emails the user can turn on or off individually: bank needs reconnecting (on by default), budget alerts (off), monthly review ready (on), weekly summary (off). Each email has a one-click unsubscribe link. | Should | R2 | 🔲 |
| FIN-FR-65 | At first sign-in, the system shall guide the user through: profile, data source (connect a bank or add recurring entries), checking categories, first budget plan and projection assumptions. Every step can be skipped and resumed later. | Should | R1 | 🔲 |

#### 4.2.7 Settings and general behaviour

| ID | Requirement | Priority | Release | Status |
|---|---|---|---|---|
| FIN-FR-70 | The user shall be able to choose one of six themes (dark, light, ocean, forest, sunset, midnight), remembered on the device. | Could | R1 | ✅ |
| FIN-FR-71 | Every destructive action (clearing entries, deleting a plan, disconnecting a bank, deleting the account) shall ask for confirmation and say what will be deleted. | Must | R1 | ✅ For every destructive action that exists; account deletion (FIN-FR-06) is planned. |
| FIN-FR-72 | When a change can't be saved, the user shall be told, and the screen shall show the saved state again. | Must | R1 | ✅ |
| FIN-FR-73 | Amounts shall be shown in their account's currency; totals that mix currencies shall be flagged. | Could | R3 | 🔲 |
| FIN-FR-74 | The interface shall be available in French and English. French is required to sell the app in Québec (Charter of the French language, section 9). | Must | R1 | 🔲 |
| FIN-FR-75 | The app shall be installable on a phone's home screen (PWA) and show the last loaded data when offline. | Could | R3 | 🔲 |

#### 4.2.8 Subscription and billing

| ID | Requirement | Priority | Release | Status |
|---|---|---|---|---|
| FIN-FR-80 | A new account shall start a free trial with every feature, without a payment card. The trial length is open question 7 (14 days proposed). | Must | R1 | 🔲 |
| FIN-FR-81 | The user shall be able to subscribe monthly or yearly, in CAD, through Stripe Checkout. Prices are shown with sales taxes (GST/HST and QST), computed by Stripe Tax from the user's province. | Must | R1 | 🔲 |
| FIN-FR-82 | The backend shall keep each user's subscription status from Stripe's webhooks (signature checked, each event applied once, out-of-order events handled), and never from what the browser reports. | Must | R1 | 🔲 |
| FIN-FR-83 | Access shall follow the status. **Trialing or active:** everything. **Past due:** everything, with a banner asking to update the card while Stripe retries the payment. **Trial ended or canceled:** read-only: the user can still view, export (FIN-FR-07) and delete (FIN-FR-06) their data, but bank syncing stops. After 30 days without a subscription, the user's banks are disconnected at Plaid, after an email warning 7 days before. | Must | R1 | 🔲 |
| FIN-FR-84 | Settings shall show the plan, the status, the next payment date and amount, and open the Stripe customer portal to change plan or card, see invoices and cancel. Cancelling takes effect at the end of the paid period. | Must | R1 | 🔲 |
| FIN-FR-85 | The user shall be emailed 3 days before the trial ends, when a payment fails, and when the subscription ends. | Should | R1 | 🔲 |
| FIN-FR-86 | Deleting the account (FIN-FR-06) shall cancel the subscription at Stripe immediately, without a refund of the current period unless the law requires one. | Must | R1 | 🔲 |

### 4.3 Non-functional requirements

#### 4.3.1 Performance

| ID | Requirement | Release | Status |
|---|---|---|---|
| FIN-NFR-01 | Pages shall finish loading in under 2 seconds for 95% of loads on a 4G connection, for a user with 10,000 transactions. | R1 | 🟡 Not measured. |
| FIN-NFR-02 | API reads shall respond in under 300 ms at the 95th percentile for that user. No database statement may run longer than 10 seconds. | R1 | 🟡 The 10-second limit is enforced; response times aren't measured. |
| FIN-NFR-03 | The first sync of a bank with 24 months of history shall complete in under 60 seconds; later syncs in under 10 seconds. | R1 | 🟡 Not measured. |
| FIN-NFR-04 | An export of up to 50,000 transactions shall be generated in under 10 seconds. | R1 | 🔲 |

#### 4.3.2 Usability

| ID | Requirement | Release | Status |
|---|---|---|---|
| FIN-NFR-05 | Every feature shall be usable on a 360-pixel-wide screen: bottom navigation bar on mobile, sidebar on desktop. | R1 | ✅ |
| FIN-NFR-06 | The interface shall meet WCAG 2.1 level AA in all six themes: text contrast of at least 4.5:1, full keyboard use, and a text or table alternative for every chart. | R2 | 🔲 |
| FIN-NFR-07 | Categorizing a typical month (about 100 transactions) shall take at most 5 minutes; the monthly review at most 10 minutes. | R2 | 🔲 |
| FIN-NFR-08 | Every displayed total shall be traceable to the transactions or entries behind it. | R2 | 🟡 |
| FIN-NFR-09 | Error messages shall be in plain language and suggest a next step, without technical codes. | R1 | 🟡 |

#### 4.3.3 Availability and reliability

| ID | Requirement | Release | Status |
|---|---|---|---|
| FIN-NFR-10 | The service shall be available at least 99.5% of each month (about 3.6 hours of downtime). | R1 | 🔲 |
| FIN-NFR-11 | The database shall be backed up automatically every day, kept 30 days and stored away from the server. A restore shall be tested before launch and then every quarter. | R1 | 🔲 |
| FIN-NFR-12 | Each bank's sync shall be atomic: if it fails, that bank's data stays as it was. One failing bank shall not stop the others. | R1 | ✅ |
| FIN-NFR-13 | Background jobs (syncs, emails) shall retry with increasing delays and record their failures. | R1 | 🔲 |
| FIN-NFR-14 | A health endpoint shall report whether the database is reachable (503 when it isn't), and an uptime monitor shall alert the operator. | R1 | 🟡 The endpoint exists; there is no monitor. |

#### 4.3.4 Security

| ID | Requirement | Release | Status |
|---|---|---|---|
| FIN-NFR-15 | Sign-in codes shall be 6 digits, single use, valid 10 minutes, stored as SHA-256 hashes and compared in constant time. The code endpoints shall accept at most 5 requests per 15 minutes per IP address, and a code shall be invalidated after 5 wrong attempts. | R1 | 🟡 Everything except the 5-attempt invalidation. |
| FIN-NFR-16 | Session tokens shall be in `HttpOnly` cookies (`Secure` in production, `SameSite=Lax`). Refresh tokens are stored hashed and rotated, and expired tokens are rejected without leeway. | R1 | ✅ |
| FIN-NFR-17 | Requests that change data shall be protected against cross-site request forgery by checking that their `Origin` header matches the frontend's address. | R1 | 🔲 Audit item 1. |
| FIN-NFR-18 | Bank access tokens shall be encrypted at rest (AES-256-GCM, key derived with HKDF from a dedicated secret). In production the backend shall refuse to start without its secrets. | R1 | ✅ |
| FIN-NFR-19 | Every data access shall be limited to the signed-in user, and automated tests shall check that a user can't read or change another user's data. | R1 | ✅ |
| FIN-NFR-20 | Each IP address shall be limited to 120 requests per minute, and request bodies to 100 KB. | R1 | ✅ |
| FIN-NFR-21 | Production shall use HTTPS only, with HSTS and security headers (Content-Security-Policy, `X-Content-Type-Options`, `frame-ancestors 'none'`, `Referrer-Policy`). | R1 | 🔲 |
| FIN-NFR-38 | Payment card details shall be entered only on Stripe's pages, never sent to or stored by the app (PCI DSS SAQ A). The app stores only Stripe's customer and subscription IDs. | R1 | 🔲 |
| FIN-NFR-22 | Every CI run shall scan dependencies for known vulnerabilities (`cargo audit`, `npm audit`); a release shall have no known high-severity vulnerability. | R1 | 🟡 `audit.yml` runs both on every pull request, on `main` and weekly. `npm audit` reports high-severity advisories in SvelteKit 2 that only SvelteKit 3 fixes. |

#### 4.3.5 Privacy and compliance

| ID | Requirement | Release | Status |
|---|---|---|---|
| FIN-NFR-23 | The system shall comply with Québec's Law 25 and with PIPEDA: published privacy policy, explicit consent before connecting a bank, a designated person in charge of personal information, a register of confidentiality incidents, and data export and deletion on request. | R1 | 🔲 |
| FIN-NFR-24 | The system shall collect only what a feature needs, show no ads, sell no data and load no third-party tracking scripts. Stripe's scripts load only on its own pages. | R1 | ✅ The phone number was removed (migration 0003). |
| FIN-NFR-25 | Logs shall never contain tokens, codes, secrets or transaction details; internal errors return a generic message. | R1 | ✅ |
| FIN-NFR-26 | Personal data shall be hosted in Canada. A privacy impact assessment shall be completed before personal information is communicated outside Québec (Plaid processes data in the United States). | R1 | 🔲 |
| FIN-NFR-27 | A deleted account's data shall be erased from the database immediately and from backups within 30 days. | R1 | 🔲 |

#### 4.3.6 Traceability and auditability

| ID | Requirement | Release | Status |
|---|---|---|---|
| FIN-NFR-28 | Security events (sign-in success and failure, reuse of a refresh token, bank connected, reconnected or disconnected, export, account deletion) shall be recorded with user, time, IP address and outcome, and kept 12 months. After an account is deleted, its events are kept without the email address. | R2 | 🟡 Failed sign-ins are logged to the console. |

#### 4.3.7 Maintainability

| ID | Requirement | Release | Status |
|---|---|---|---|
| FIN-NFR-29 | The backend shall keep its layers: routes, then services, then repositories. SQL lives only in repositories. | R1 | ✅ |
| FIN-NFR-30 | The API contract shall be defined once in `models.rs`; the TypeScript types are generated from it, and a test fails when they're out of date. | R1 | ✅ |
| FIN-NFR-31 | The backend shall pass `cargo clippy -D warnings` with no `unwrap`, `expect` or `unsafe` outside tests, and the frontend shall pass `svelte-check` with 0 errors. | R1 | ✅ |
| FIN-NFR-32 | Every endpoint shall be covered by an end-to-end test against a scratch database, run by CI on every push; backend line coverage shall be at least 70%. | R1 | 🟡 `tests/api.rs` covers every endpoint and CI runs it on every push; coverage isn't measured yet. |
| FIN-NFR-33 | Every database change shall be a numbered migration in `apps/backend/migrations/`, applied automatically before each deployment and recorded in the database. A migration that has run is never edited, and migrations stay compatible with the previous release so it can be rolled back to. | R1 | ✅ |

#### 4.3.8 Portability

| ID | Requirement | Release | Status |
|---|---|---|---|
| FIN-NFR-34 | The app shall work on the latest two versions of Chrome, Edge, Firefox and Safari, on iOS Safari 16 or later and on Android Chrome. | R1 | 🟡 Not tested systematically. |
| FIN-NFR-35 | Exports shall be CSV (UTF-8 with a byte-order mark for Excel, RFC 4180, ISO 8601 dates, dot as decimal separator) and JSON. | R1 | 🔲 |
| FIN-NFR-36 | The backend and frontend shall each deploy as a container image, needing only PostgreSQL 16. A push to `main` shall deploy to staging automatically, and production shall run the same images after approval, with a one-step rollback. | R1 | 🟡 Images, migrations and the pipeline exist (`docs/DEPLOYMENT.md`); the DigitalOcean environments aren't set up yet. |

#### 4.3.9 Capacity and scalability

| ID | Requirement | Release | Status |
|---|---|---|---|
| FIN-NFR-37 | One server with 2 vCPUs and 4 GB of memory shall serve 1,000 users with 10,000 transactions each while meeting FIN-NFR-01 and FIN-NFR-02. | R2 | 🔲 |

---

## 5. User documentation and help

| ID | Requirement | Release | Status |
|---|---|---|---|
| FIN-DOC-01 | `README.md` shall explain how to install, configure and run the project. | R1 | ✅ |
| FIN-DOC-02 | This SRS shall be kept current: a requirement's status changes in the same commit that implements it. | R1 | ✅ |
| FIN-DOC-03 | The app shall explain financial terms where they appear, in tooltips: surplus, savings rate, real value, dividend yield, FI target, transfer. | R2 | 🔲 |
| FIN-DOC-04 | A help page shall answer: how bank sync works and what access it grants, what is stored, how categories and rules work, and how to export or delete data. | R2 | 🔲 |
| FIN-DOC-05 | A privacy policy and terms of use shall be published and linked from sign-up and settings. | R1 | 🔲 |
| FIN-DOC-06 | Documentation is written in English first; a French version follows the French interface (FIN-FR-74). | R3 | 🔲 |

---

## 6. Design constraints

| ID | Constraint |
|---|---|
| FIN-DC-01 | **Frontend:** SvelteKit 2 and Svelte 5, Vite, Tailwind CSS 4, shadcn-svelte (bits-ui) and chart.js. Pages load their data on the server, in `+page.server.ts`. |
| FIN-DC-02 | **Backend:** Rust with axum, sqlx (queries checked at run time) and tokio, organized as one deployable service with internal modules, not microservices. Background jobs run as tasks inside the backend; there is no message broker. This suits a single developer and can be split later if needed. |
| FIN-DC-03 | **Data:** PostgreSQL 16 is the only data store. Money is stored as `NUMERIC(14,2)`, never as floating point, and dates as `DATE`. No Redis or NoSQL store. |
| FIN-DC-04 | **API:** REST and JSON, versioned under `/v1`. Errors are always `{ "message": ... }`. The contract lives in `models.rs`. |
| FIN-DC-05 | **Bank data** comes only through Plaid's read-only products (Transactions, Balance). The app never moves money or sees bank credentials. |
| FIN-DC-06 | **Authentication** uses one-time email codes; no passwords are stored. |
| FIN-DC-07 | **Single instance:** the rate limiter keeps its counters in memory, so running several backend instances requires moving them to PostgreSQL first. Behind DigitalOcean's load balancer it reads the client's address from `do-connecting-ip` (`CLIENT_IP_HEADER`). |
| FIN-DC-09 | **Payments** go through Stripe (Checkout, Billing, customer portal, Stripe Tax). The app never handles card numbers. |
| FIN-DC-08 | **Development environment:** WSL2 (Ubuntu), Docker Desktop for PostgreSQL (port 5433), Rust stable through rustup, Node.js 20 or later, Git. Build output (`CARGO_TARGET_DIR`) is kept outside the synced project folder. |

---

## 7. Interfaces

### 7.1 User interface prototypes

These wireframes show the layout and content of each screen, not its final look. Elements in **`{braces}`** are proposed by this SRS; everything else exists today. Numbers are illustrative but consistent within each screen.

**FIN-P-01: Onboarding, step 2** (FIN-FR-65, FIN-UC-06)

```text
┌────────────────────────────────────────────────────────────────────────────┐
│ Welcome, Alex                                                  Step 2 of 4 │
├────────────────────────────────────────────────────────────────────────────┤
│                                                                            │
│  Where should your numbers come from?                                      │
│                                                                            │
│  ┌ Connect my bank (recommended) ──┐  ┌ Enter it myself ────────────────┐  │
│  │ Accounts and transactions       │  │ Add your salary, rent and bills │  │
│  │ import by themselves.           │  │ as recurring entries. You can   │  │
│  │ Read-only: the app can never    │  │ connect a bank later.           │  │
│  │ move money.                     │  │                                 │  │
│  │                                 │  │                                 │  │
│  │ Country [ Canada         v ]    │  │                                 │  │
│  │         [ Connect with Plaid ]  │  │              [ Add entries ]    │  │
│  └─────────────────────────────────┘  └─────────────────────────────────┘  │
│                                                                            │
│  What we store and why >                                     Skip for now  │
├────────────────────────────────────────────────────────────────────────────┤
│  1 Profile    > 2 Data source    3 Check categories    4 First plan        │
└────────────────────────────────────────────────────────────────────────────┘
```

**FIN-P-02: Overview, desktop** (FIN-FR-60, FIN-FR-61, FIN-FR-50, FIN-FR-62)

```text
┌───────────────┬──────────────────────────────────────────────────────────────┐
│ Runway        │ Overview                        < November 2026 >   [ Sync ] │
│               ├──────────────────────────────────────────────────────────────┤
│ > Overview    │ ┌ {Monthly review} ────────────────────────────────────────┐ │
│   Budget      │ │ October is over: review it in about 5 minutes. [ Start ] │ │
│   Transactions│ └──────────────────────────────────────────────────────────┘ │
│   {Goals}     │ ┌ Income ────┐ ┌ Expenses ──┐ ┌ Net ───────┐ ┌ {Net worth} ┐ │
│   {Net worth} │ │ $5,000     │ │ $3,240     │ │ +$1,760    │ │ $48,200     │ │
│   Projection  │ │ +2% vs Oct │ │ -8% vs Oct │ │ 35% saved  │ │ +1.9k/month │ │
│   Settings    │ └────────────┘ └────────────┘ └────────────┘ └─────────────┘ │
│               │ ┌ Spending by category ─────┐ ┌ Daily spending vs October ─┐ │
│               │ │ Housing    46% █████████  │ │ $3k                  ..--  │ │
│               │ │ Food       18% ███        │ │                 ..--' ___/ │ │
│               │ │ Transport   9% █          │ │            ..--'  ___/     │ │
│               │ │ Shopping    8% █          │ │ $1k   ..--'   ___/         │ │
│               │ │ Other      19% ███        │ │    .-'   ____/             │ │
│               │ │ {select a row: its txns}  │ │ $0 1     8    15   22  30  │ │
│               │ └───────────────────────────┘ │ ... October  ___ November  │ │
│               │                               └────────────────────────────┘ │
│               │ ┌ Budget: Monthly (*) 62% of month ─┐ ┌ Recent ────────────┐ │
│               │ │ Food      ███████░░░  310 / 400   │ │ Nov 20 Metro   -84 │ │
│               │ │ Transport ██████████  205 / 200 ! │ │ Nov 19 Hydro   -61 │ │
│               │ │ Fun       ███░░░░░░░   60 / 200   │ │ Nov 15 Pay  +2,500 │ │
│               │ │ {Everything else}     140         │ │ All transactions > │ │
│               │ └───────────────────────────────────┘ └────────────────────┘ │
└───────────────┴──────────────────────────────────────────────────────────────┘
```

**FIN-P-03: Overview, mobile** (FIN-NFR-05)

```text
┌─────────────────────────────────────┐
│ Overview               < Nov 2026 > │
├─────────────────────────────────────┤
│ ┌ Income ───────┐ ┌ Expenses ─────┐ │
│ │ $5,000        │ │ $3,240        │ │
│ └───────────────┘ └───────────────┘ │
│ ┌ Net ──────────┐ ┌ {Net worth} ──┐ │
│ │ +$1,760       │ │ $48,200       │ │
│ └───────────────┘ └───────────────┘ │
│ ┌ Spending ───────────────────────┐ │
│ │ Housing   46% █████████         │ │
│ │ Food      18% ███               │ │
│ │ Other     36% ███████           │ │
│ └─────────────────────────────────┘ │
│ ┌ Recent ─────────────────────────┐ │
│ │ Nov 20 Metro                -84 │ │
│ │ Nov 19 Hydro                -61 │ │
│ └─────────────────────────────────┘ │
│   v pull down to refresh            │
├─────────────────────────────────────┤
│ Home  Budget  Proj  Txns  Settings  │
└─────────────────────────────────────┘
```

**FIN-P-04: Transactions, editing a category and saving a rule** (FIN-FR-20, FIN-FR-23, FIN-FR-26)

```text
┌───────────────┬──────────────────────────────────────────────────────────────┐
│ Runway        │ Transactions                          [ Filters ]  [ + Add ] │
│               ├──────────────────────────────────────────────────────────────┤
│   Overview    │ Bank (279) | Manual | Recurring         Month [ Nov 2026 v ] │
│   Budget      │ [ Search name or merchant...                            ]    │
│ > Transactions│ Date    Name              Category               Amount      │
│   {Goals}     │ Nov 20  METRO PLUS #482   Food > Groceries       -84.12      │
│   {Net worth} │ Nov 19  HYDRO-QUEBEC      Housing > Utility      -61.40      │
│   Projection  │ Nov 18  STARBUCKS #1234   (uncategorized)         -6.25 <    │
│   Settings    │ ┌ Edit: STARBUCKS #1234 ───────────────────────────────────┐ │
│               │ │ Category [ Food        v ]   Sub-category [ Coffee  v ]  │ │
│               │ │ Type (x) Expense ( ) Income     [ ] Internal transfer    │ │
│               │ │ [x] Apply to similar transactions (6 found)              │ │
│               │ │                                     [ Cancel ]  [ Save ] │ │
│               │ └──────────────────────────────────────────────────────────┘ │
│               │ ┌ {Save as a rule} ────────────────────────────────────────┐ │
│               │ │ 6 transactions updated. Do the same for future ones?     │ │
│               │ │ When the name contains [ starbucks ] -> Food > Coffee    │ │
│               │ │                           [ No thanks ]  [ Create rule ] │ │
│               │ └──────────────────────────────────────────────────────────┘ │
│               │ Nov 15  PAYROLL ACME INC  Salary              +2,500.00      │
│               │ {12 uncategorized: show them}               < 1 2 3 ... 14 > │
└───────────────┴──────────────────────────────────────────────────────────────┘
```

**FIN-P-05: Budget for the month** (FIN-FR-39, FIN-FR-40, FIN-FR-42)

```text
┌───────────────┬──────────────────────────────────────────────────────────────┐
│ Runway        │ Budget                      Plan [ Monthly *  v ]  [ + New ] │
│               ├──────────────────────────────────────────────────────────────┤
│   Overview    │ < November 2026 >                   62% of the month elapsed │
│ > Budget      │ ┌ {Alert} ─────────────────────────────────────────────────┐ │
│   Transactions│ │ Transport is over by $5; Shopping is at 90%.             │ │
│   {Goals}     │ └──────────────────────────────────────────────────────────┘ │
│   {Net worth} │ Line          Progress       Spent/Budget  Status            │
│   Projection  │ Housing       ██████████████  1500 / 1500  Fully used        │
│   Settings    │ Food          ██████████░░░░   310 / 400   On track          │
│               │ Transport     ██████████████   205 / 200   Over by 5         │
│               │ Shopping      ████████████░░   180 / 200   Close             │
│               │ Fun           ████░░░░░░░░░░    60 / 200   On track          │
│               │ Subscriptions █████████░░░░░    35 / 50    On track          │
│               │ {Everything else}              140         not in any line   │
│               │ ┌ This month ──────────────────────────────────────────────┐ │
│               │ │ Budget 2,550   Spent 2,430   Left 120   Income 5,000     │ │
│               │ └──────────────────────────────────────────────────────────┘ │
│               │ [ Plan vs actual chart ] [ Edit ] [ * Favorite ] [ Delete ]  │
└───────────────┴──────────────────────────────────────────────────────────────┘
```

**FIN-P-06: New budget plan from history** (FIN-FR-41)

```text
┌────────────────────────────────────────────────────────────────────┐
│ New budget plan                                              [ x ] │
├────────────────────────────────────────────────────────────────────┤
│ Name [ Monthly 2027                ]                               │
│ {Start from}  (x) My average of the last 3 months  ( ) Empty       │
│                                                                    │
│ Category            Avg/month    Budget                            │
│ Housing                 1,500    [  1,500 ] monthly                │
│ Food                      421    [    400 ] monthly                │
│ Transport                 188    [    200 ] monthly                │
│ Subscriptions              54    [     50 ] monthly                │
│ Travel                     95    [  1,200 ] yearly                 │
│ Salary (income)         5,000    [  5,000 ] monthly                │
│ [ + Add line ]                                                     │
├────────────────────────────────────────────────────────────────────┤
│ Expenses 2,250 / month   Income 5,000   Saves 2,750 (55%)          │
│                                          [ Cancel ]  [ Save plan ] │
└────────────────────────────────────────────────────────────────────┘
```

**FIN-P-07: Goals** (FIN-FR-43)

```text
┌───────────────┬──────────────────────────────────────────────────────────────┐
│ Runway        │ Goals                                         [ + New goal ] │
│               ├──────────────────────────────────────────────────────────────┤
│   Overview    │ Goals need 2,315 / month         Surplus 1,760: short by 555 │
│   Budget      │ ┌ Emergency fund ──────────────────────────────────────────┐ │
│   Transactions│ │ 6,000 of 10,000                              by Jun 2027 │ │
│ > {Goals}     │ │ ████████████████████████░░░░░░░░░░░░░░░░ 60%             │ │
│   {Net worth} │ │ Needs 571 / month                               On track │ │
│   Projection  │ └──────────────────────────────────────────────────────────┘ │
│   Settings    │ ┌ Trip to Japan ───────────────────────────────────────────┐ │
│               │ │ 1,200 of 4,500                               by Oct 2027 │ │
│               │ │ ██████████░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░ 27%             │ │
│               │ │ Needs 300 / month                               On track │ │
│               │ └──────────────────────────────────────────────────────────┘ │
│               │ ┌ House down payment ──────────────────────────────────────┐ │
│               │ │ 8,000 of 60,000 (Savings ..9930)             by Dec 2029 │ │
│               │ │ █████░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░ 13%             │ │
│               │ │ Needs 1,444 / month                               Behind │ │
│               │ └──────────────────────────────────────────────────────────┘ │
└───────────────┴──────────────────────────────────────────────────────────────┘
```

**FIN-P-08: Net worth** (FIN-FR-50 to FIN-FR-52)

```text
┌───────────────┬──────────────────────────────────────────────────────────────┐
│ Runway        │ Net worth                                  [ 1M | 1Y | All ] │
│               ├──────────────────────────────────────────────────────────────┤
│   Overview    │ $48,200                                   +$1,900 this month │
│   Budget      │ $50k                                         ..--'           │
│   Transactions│                                    ..--''''                  │
│   {Goals}     │ $40k                  ..--''''''''                           │
│ > {Net worth} │           ..--''''''                                         │
│   Projection  │ $30k ''''                                                    │
│   Settings    │      Dec   Feb   Apr   Jun   Aug   Oct   Dec                 │
│               │ ┌ Assets ────────────────────┐ ┌ Debts ────────────────────┐ │
│               │ │ Chequing ..4821      3,150 │ │ Visa ..1002        -1,350 │ │
│               │ │ Savings ..9930      12,400 │ │ Student loan       -4,500 │ │
│               │ │ TFSA (manual)       24,000 │ │                           │ │
│               │ │ Car (manual)        14,500 │ │                           │ │
│               │ │ Total               54,050 │ │ Total              -5,850 │ │
│               │ └────────────────────────────┘ └───────────────────────────┘ │
│               │ [ + Add asset or debt ]   Bank balances update on every sync │
└───────────────┴──────────────────────────────────────────────────────────────┘
```

**FIN-P-09: Projection with an FI target** (FIN-FR-53 to FIN-FR-56)

```text
┌───────────────┬──────────────────────────────────────────────────────────────┐
│ Runway        │ Projection             Source [ Finance data (automatic) v ] │
│               ├──────────────────────────────────────────────────────────────┤
│   Overview    │ Return [ 7 ]%  Years [ 20 ]  Start [ 0 ]  Dividends [ 2 ]%   │
│   Budget      │ Income growth [ 2 ]%   Expense growth [ 2 ]%                 │
│   Transactions│ [x] Pessimistic [ 4 ]%  [x] Optimistic [ 10 ]%  [ ] Real (3%)│
│   {Goals}     │ $1.5M |                                       .' optimistic  │
│   {Net worth} │       |                                   .'                 │
│ > Projection  │ $1.0M | - - - - - - - - - - - - - - - - x - - - - FI target  │
│   Settings    │       |                           .'  ..--'' base            │
│               │ $0.5M |                  ..--''..--''..--'' pessimistic      │
│               │       |     ...---''''...--''                                │
│               │    $0 +-----------+-----------+-----------+------            │
│               │      2026        2031        2036        2041                │
│               │ ┌ Financial independence ──────────────────────────────────┐ │
│               │ │ Target [ 1,000,000 ]  {or 25 x yearly expenses: 972,000} │ │
│               │ │ Reached in 2044 (base), 2040 (optimistic), 2051 (pessim.)│ │
│               │ │ {The target and scenarios are saved with your settings}  │ │
│               │ └──────────────────────────────────────────────────────────┘ │
│               │ Year   Invested     Gain    Balance   (table below the chart)│
└───────────────┴──────────────────────────────────────────────────────────────┘
```

**FIN-P-10: Monthly review, step 3** (FIN-FR-62)

```text
┌──────────────────────┬───────────────────────────────────────────────────────┐
│ October review       │ Step 3 of 6: Budget results          [ Finish later ] │
│                      ├───────────────────────────────────────────────────────┤
│ [x] 1 Categorize     │ You stayed within 5 of your 6 budget lines.           │
│ [x] 2 Recurring      │                                                       │
│  >  3 Budget results │ Housing       ████████████  1500 / 1500  ok           │
│ [ ] 4 What changed   │ Food          ███████████░   392 / 400   ok           │
│ [ ] 5 Savings, goals │ Transport     ████████████   230 / 200   over 30      │
│ [ ] 6 Next month     │ Shopping      ███████░░░░░   120 / 200   ok           │
│                      │ Fun           ████████░░░░   140 / 200   ok           │
│                      │ Subscriptions ███████████░    48 / 50    ok           │
│                      │                                                       │
│                      │ ┌ Suggestion ───────────────────────────────────────┐ │
│                      │ │ Transport was over budget 2 months in a row.      │ │
│                      │ │ Raise it to 230 in next month's plan?             │ │
│                      │ │                         [ Keep 200 ]  [ Use 230 ] │ │
│                      │ └───────────────────────────────────────────────────┘ │
│                      │                                                       │
│                      │ [ Back ]                       [ Next: What changed ] │
└──────────────────────┴───────────────────────────────────────────────────────┘
```

**FIN-P-11: Settings, with a bank that needs reconnecting** (FIN-FR-15, FIN-FR-64, FIN-FR-06, FIN-FR-07)

```text
┌───────────────┬──────────────────────────────────────────────────────────────┐
│ Runway        │ Settings                                                     │
│               ├──────────────────────────────────────────────────────────────┤
│   Overview    │ ┌ Bank connections (Plaid) ────────────────────────────────┐ │
│   Budget      │ │ Northern Bank, 3 accounts                 Synced 2 h ago │ │
│   Transactions│ │ Maple Credit Union, 1 account            {Needs sign-in} │ │
│   {Goals}     │ │ {The bank asks you to sign in again to keep syncing.}    │ │
│   {Net worth} │ │                          {[ Reconnect ]}  [ Disconnect ] │ │
│   Projection  │ │ [ + Connect another bank ]   Country [ Canada v ]        │ │
│ > Settings    │ └──────────────────────────────────────────────────────────┘ │
│               │ ┌ {Email notifications} ───────────────────────────────────┐ │
│               │ │ [x] Bank needs attention   [ ] Budget alerts (80%, 100%) │ │
│               │ │ [x] Monthly review ready   [ ] Weekly summary            │ │
│               │ └──────────────────────────────────────────────────────────┘ │
│               │ ┌ {Privacy and data} ──────────────────────────────────────┐ │
│               │ │ Download my data                       [ CSV ]  [ JSON ] │ │
│               │ │ Delete my account                  [ Delete account... ] │ │
│               │ └──────────────────────────────────────────────────────────┘ │
│               │ Theme  ( ) Dark  (x) Light  ( ) Ocean  ( ) Forest  ( ) ...   │
└───────────────┴──────────────────────────────────────────────────────────────┘
```

### 7.2 Software interfaces

| Interface | Used for | Status |
|---|---|---|
| Plaid `/link/token/create` | Open Plaid Link for a new connection. | ✅ |
| Plaid `/link/token/create` with an access token | Open Plaid Link in update mode, to reconnect (FIN-FR-15). | 🔲 |
| Plaid `/item/public_token/exchange` | Exchange Link's public token for a long-lived access token. | ✅ |
| Plaid `/transactions/sync` | Fetch added, modified and removed transactions since the cursor. | ✅ |
| Plaid `/accounts/balance/get` | Refresh account balances. | ✅ |
| Plaid `/item/remove` | Revoke access when a bank is disconnected or the account deleted (FIN-FR-06, FIN-FR-16). | 🟡 Used on disconnect; account deletion is planned. |
| Plaid webhooks (`SYNC_UPDATES_AVAILABLE`, `ITEM` errors) | Sync soon after new data, and detect connections that need the user (FIN-FR-14, FIN-FR-15). Webhooks must be verified with Plaid's signature. | 🔲 |
| SMTP (lettre) | Sign-in codes; notifications later (FIN-FR-64). | ✅ |

### 7.3 Communication interfaces: REST API

All routes are under `/v1` and, except `/v1/auth/*` and `/health`, require a session. The request and response types are in `models.rs`.

| Method and path | Purpose | Status |
|---|---|---|
| `POST /v1/auth/register` | Create an account and send a code | ✅ |
| `POST /v1/auth/request-code` | Send a sign-in code | ✅ |
| `POST /v1/auth/verify-code` | Check the code, start a session | ✅ |
| `POST /v1/auth/refresh` | Rotate the refresh token | ✅ |
| `POST /v1/auth/logout` | End the session | ✅ |
| `GET /v1/auth/me` | Current user | ✅ |
| `GET /v1/user/finance` | Recurring entries, settings and categories in one call | ✅ |
| `GET`, `PUT /v1/settings` | Projection assumptions | ✅ |
| `GET`, `POST /v1/budgets`; `PUT`, `DELETE /v1/budgets/{id}`; `PUT /v1/budgets/{id}/favorite` | Budget plans | ✅ |
| `GET /v1/plaid/state` | Banks, accounts, recent transactions | ✅ |
| `POST /v1/plaid/link-token`, `POST /v1/plaid/exchange-public-token` | Connect a bank | ✅ |
| `POST /v1/plaid/sync` | Sync every bank | ✅ |
| `DELETE /v1/plaid/connection?itemId=` | Disconnect a bank | ✅ |
| `GET`, `POST /v1/transactions`; `PATCH`, `DELETE /v1/transactions/{id}` | Transactions | ✅ |
| `GET /v1/transactions/summary?month=&previousMonth=` | Month totals and breakdowns | ✅ |
| `GET`, `POST /v1/transactions/categories` | Categories | ✅ |
| `GET`, `POST /v1/transactions/entries`; `PUT /v1/transactions/revenues`, `PUT /v1/transactions/costs` | Recurring entries | ✅ |
| `GET /health` | Health check | ✅ |
| `PATCH /v1/user/profile` | Edit profile (FIN-FR-05) | 🔲 |
| `DELETE /v1/user` | Delete account (FIN-FR-06) | 🔲 |
| `GET /v1/user/export?format=csv\|json` | Export (FIN-FR-07) | 🔲 |
| `POST /v1/auth/logout-all` | Sign out everywhere (FIN-FR-08) | 🔲 |
| `POST /v1/plaid/link-token` with `itemId` | Reconnect (FIN-FR-15) | 🔲 |
| `POST /v1/plaid/webhook` | Plaid webhooks (FIN-FR-14) | 🔲 |
| `PATCH`, `DELETE /v1/transactions/categories/{id}` | Rename or hide a category (FIN-FR-27) | 🔲 |
| `GET`, `POST /v1/rules`; `PUT`, `DELETE /v1/rules/{id}`; `POST /v1/rules/{id}/apply` | Categorization rules (FIN-FR-26) | 🔲 |
| `GET /v1/budgets/suggestion?months=3` | Plan proposed from history (FIN-FR-41) | 🔲 |
| `GET`, `POST /v1/goals`; `PUT`, `DELETE /v1/goals/{id}`; `POST /v1/goals/{id}/contributions` | Goals (FIN-FR-43) | 🔲 |
| `GET /v1/net-worth?range=`; `GET`, `POST /v1/assets`; `PUT`, `DELETE /v1/assets/{id}` | Net worth (FIN-FR-50 to FIN-FR-52) | 🔲 |
| `GET`, `PUT /v1/notifications/preferences` | Notification choices (FIN-FR-64) | 🔲 |
| `GET /v1/reviews/{month}`; `POST /v1/reviews/{month}/complete` | Monthly review (FIN-FR-62) | 🔲 |

---

## 8. Licensing requirements

The source code is proprietary: all rights reserved by its author unless a license is chosen later. Dependencies must use licenses that allow commercial use (MIT, Apache-2.0, BSD, ISC, MPL-2.0); a license check (`cargo deny`, `license-checker` for npm) shall run in CI from R1. Using Plaid requires accepting Plaid's developer terms and showing its end-user privacy policy in Link.

## 9. Legal, copyright and other notices

- Runway and its content (source code, documentation, visuals) are protected by copyright.
- **Not financial advice.** The projection and FI pages shall state that results depend on the user's own assumptions and aren't investment, tax or retirement advice.
- **Privacy law.** Users are in Québec and Canada, so Law 25 and PIPEDA apply (FIN-NFR-23 to FIN-NFR-27). Before opening the app to anyone other than its author, publish the privacy policy, designate the person in charge of personal information, and complete the privacy impact assessment for the transfer to Plaid.
- **French language.** The app is offered commercially in Québec, so the Charter of the French language requires a French interface: FIN-FR-74 is a Must for R1.
- **Consumer protection and taxes.** Subscription terms (price, renewal, cancellation) must be shown before payment and in the terms of use, as Québec's Consumer Protection Act requires for distance contracts. Sales taxes: open question 8.

## 10. Applicable standards

| ID | Standard | Applies to |
|---|---|---|
| FIN-STD-01 | ISO/IEC 25010 | Organization of the non-functional requirements (section 4.3). |
| FIN-STD-02 | WCAG 2.1, level AA | Interface (FIN-NFR-06). |
| FIN-STD-03 | OWASP ASVS 4.0, level 2 | Security checks before R1, as the app handles financial data. |
| FIN-STD-04 | RFC 4180, ISO 8601, ISO 4217 | CSV export, dates and currency codes (FIN-NFR-35). |

---

## 11. Release plan

```mermaid
flowchart LR
    R1["<b>R1: Ship</b><br/>safe, private, reliable<br/>with real users"]
    R2["<b>R2: Plan better</b><br/>goals, net worth, rules,<br/>monthly review, alerts"]
    R3["<b>R3: Later</b><br/>insights, splits, French,<br/>PWA, currencies"]
    R1 --> R2 --> R3
```

### R1: Ship

Goal: someone other than the author can use the app safely, with their real bank, and leave with their data.

- **Privacy rights:** delete account (FIN-FR-06), export (FIN-FR-07), ~~phone removed (FIN-FR-01, FIN-NFR-24)~~, policy pages (FIN-DOC-05), Law 25 tasks (FIN-NFR-23, FIN-NFR-26, FIN-NFR-27).
- **Subscription:** trial, Stripe Checkout, webhooks, access by status, customer portal, billing emails (FIN-FR-80 to FIN-FR-86, FIN-NFR-38).
- **French interface** (FIN-FR-74), required to sell in Québec.
- **Bank reliability:** ~~24 months of history (FIN-FR-12)~~, daily sync and webhooks (FIN-FR-14), reconnect (FIN-FR-15), ~~revoke on disconnect (FIN-FR-16)~~, clear errors (FIN-FR-17).
- **Correctness:** ~~private categories (FIN-FR-27)~~, category rename and hide (FIN-FR-27), ~~confirmations (FIN-FR-71)~~, ~~save errors shown (FIN-FR-72)~~, ~~saved FI target (FIN-FR-56)~~, FI target suggestion (FIN-FR-56).
- **First run:** onboarding (FIN-FR-65).
- **Security:** CSRF origin check (FIN-NFR-17), 5-attempt code limit (FIN-NFR-15), HTTPS and headers (FIN-NFR-21), dependency audit (FIN-NFR-22).
- **Operations:** ~~container images, migrations and the deployment pipeline (FIN-NFR-33, FIN-NFR-36)~~, DigitalOcean staging and production set up (FIN-NFR-36), daily backups and a tested restore (FIN-NFR-11), uptime monitor (FIN-NFR-14), job retries (FIN-NFR-13), ~~CI with end-to-end tests~~ and a coverage report (FIN-NFR-32).

**Definition of done for R1:** every Must and every R1 requirement is ✅; the end-to-end suite runs green in CI and `audit.yml` is green; a restore from backup has been done once; the privacy policy and terms of use are published; a test subscription has gone through trial, payment, failed payment and cancellation in Stripe's test mode.

### R2: Plan better

Goals (FIN-FR-43), net worth (FIN-FR-50 to FIN-FR-52, FIN-FR-57), categorization rules (FIN-FR-26), budget from history (FIN-FR-41), "Everything else" (FIN-FR-40), budget alerts (FIN-FR-42), monthly review (FIN-FR-62), notifications (FIN-FR-64), drill-down (FIN-FR-61), uncategorized count (FIN-FR-32), upcoming bills (FIN-FR-29), profile editing (FIN-FR-05), manual transaction editing (FIN-FR-22), sign out everywhere (FIN-FR-08), accessibility (FIN-NFR-06), audit events (FIN-NFR-28), help (FIN-DOC-03, FIN-DOC-04).

### R3: Later

Insights (FIN-FR-63), goal priorities (FIN-FR-44), split transactions (FIN-FR-30), notes (FIN-FR-31), several currencies (FIN-FR-73), French documentation (FIN-DOC-06), installable app (FIN-FR-75).

## 12. Open questions

### Decided (2026-12-06)

| # | Question | Decision | Effect on requirements |
|---|---|---|---|
| 1 | Who is R1 for? | **The public.** | Everything in R1 applies, including Law 25 (FIN-NFR-23 to FIN-NFR-27). |
| 2 | Free or paid? | **A paid subscription**, with a free trial. | Adds FIN-UC-26, FIN-FR-80 to FIN-FR-86, FIN-NFR-38 and FIN-DC-09. Selling in Québec makes the French interface a Must (FIN-FR-74). |
| 3 | Product name | **Runway** (working name). | Trademark (CIPO), domain and app store availability still to check before the policy pages are written. |
| 4 | Hosting | **DigitalOcean, Toronto:** App Platform and Managed PostgreSQL 16. | FIN-AD-05, FIN-NFR-36, `docs/DEPLOYMENT.md`. |
| 5 | Is the phone number needed? | **No: removed.** Plaid Link asks for one itself when its "remember me" feature applies. | FIN-FR-01, FIN-NFR-24 (migration 0003). |
| 6 | Investment accounts | **Balances only.** Net worth (FIN-FR-50) needs only each account's balance, which the current Plaid products return. Holdings (Plaid Investments) can come later. | No change to R2. |

### Still open

7. **Price and trial.** Monthly and yearly price in CAD, and the trial length (14 days proposed). The price must cover Plaid's monthly cost per connected bank (ask Plaid sales for production pricing), Stripe's fees and hosting.
8. **Sales taxes.** When to register for GST/HST and QST (the small-supplier threshold is $30,000 of revenue over four quarters), and whether Stripe Tax collects from the start.
9. **Institution coverage.** Is Wealthsimple (and each target bank) supported by Plaid in production? Where it isn't, manual assets (FIN-FR-52) are the fallback for net worth.
10. **Business structure.** Sole proprietorship or corporation: Stripe, Plaid's production agreement and the privacy policy need the legal name of the business.

---

## Appendix A: Use-case specifications

### FIN-UC-01: Sign up or sign in with an email code ✅

**Brief description:** The visitor gets into their account with a code sent by email, without a password.
**Actors:** Visitor (primary), email provider.
**Preconditions:** None.

**Basic flow**
1. The visitor opens the app and is sent to the sign-in page.
2. The visitor enters their email address.
3. The system emails a 6-digit code, valid for 10 minutes.
4. The visitor enters the code.
5. The system checks it, starts a session and opens the overview (onboarding the first time, FIN-FR-65).

**Alternative flows**
- **A1. New visitor:** at step 2 the visitor chooses "Create an account" and also enters their name and date of birth. The flow continues at step 3.
- **A2. Wrong or expired code:** the system says so and offers to send a new code. After 5 wrong attempts the code stops working (FIN-NFR-15).
- **A3. Too many requests:** after 5 calls to the code endpoints (sending or checking) in 15 minutes from the same IP address, the system asks the visitor to wait.

**Special requirements:** FIN-NFR-15, FIN-NFR-16.
**Postconditions:** The user is signed in on this device for up to 30 days of activity.

### FIN-UC-06: Connect a bank ✅

**Brief description:** The user links a bank so its accounts and transactions are imported.
**Actors:** User (primary), Plaid.
**Preconditions:** The user is signed in.

**Basic flow**
1. The user chooses "Connect a bank" in onboarding or settings, and the institution's country.
2. The system asks Plaid for a link token and opens Plaid Link.
3. The user picks their bank and signs in to it inside Plaid Link.
4. The system exchanges Plaid's public token for an access token and stores it encrypted.
5. The system syncs the new bank (FIN-UC-07) and shows its accounts and transactions.

**Alternative flows**
- **A1. User closes Plaid Link:** nothing is saved; the page stays as it was.
- **A2. Plaid unavailable:** the system says the bank couldn't be connected and to try again later.
- **A3. Same bank connected twice** *(planned)*: the system warns that this bank is already connected and offers to reconnect it instead (FIN-UC-08), so accounts aren't duplicated.

**Special requirements:** FIN-NFR-18, FIN-NFR-03. The user must have consented to the privacy policy (FIN-NFR-23).
**Postconditions:** The connection, its accounts and its transactions are stored; the overview uses bank data.

### FIN-UC-08: Reconnect a bank 🔲

**Brief description:** The user signs in to their bank again when it requires it, without losing anything.
**Actors:** User (primary), Plaid, scheduler, email provider.
**Preconditions:** A sync failed with `ITEM_LOGIN_REQUIRED`, or Plaid announced `PENDING_EXPIRATION`.

**Basic flow**
1. The system marks the connection as needing attention, shows a banner on every page and, if enabled, sends an email.
2. The user selects "Reconnect".
3. The system opens Plaid Link in update mode for that connection.
4. The user signs in to their bank.
5. The system syncs the connection; transactions and categories are unchanged, and new ones are added.

**Alternative flows**
- **A1. The user disconnects instead:** see FIN-UC-09.
- **A2. Reconnecting fails again:** the banner stays, with Plaid's reason in plain language.

**Postconditions:** The connection syncs normally again.

### FIN-UC-11: Categorize a transaction and similar ones ✅

**Brief description:** The user corrects a transaction and, optionally, every similar one and future ones.
**Actors:** User.
**Preconditions:** The user is signed in and has at least one transaction.

**Basic flow**
1. The user selects a transaction in the list.
2. The system shows its category, sub-category, type and transfer flag.
3. The user changes them and ticks "Apply to similar transactions".
4. The system shows how many transactions match, then saves the change on all of them.
5. *(Planned, FIN-FR-26)* The system offers to save a rule for future transactions; the user accepts and can adjust the matching text.

**Alternative flows**
- **A1. Marked as transfer:** the transaction leaves the income and expense totals.
- **A2. Save fails:** the system says so and shows the previous values (FIN-FR-72).

**Postconditions:** The change survives later syncs (FIN-FR-13); with a rule, future matching transactions arrive categorized.

### FIN-UC-16: Create or edit a budget plan ✅

**Brief description:** The user creates a named plan with one line per category.
**Actors:** User.
**Preconditions:** The user is signed in.

**Basic flow**
1. The user selects "New budget".
2. *(Planned, FIN-FR-41)* The system offers to start from the average of the last 3 months.
3. The user names the plan and adds lines: category or sub-category, amount, period and type.
4. The system shows the monthly total and what it leaves as savings.
5. The user saves; if it's their first plan, it becomes the favorite.

**Alternative flows**
- **A1. Invalid line:** an amount that isn't positive, or a category whose type doesn't match the line's, is refused with a message on that line.
- **A2. Edit:** the user opens an existing plan, changes it and saves; the lines are replaced together.

**Postconditions:** The plan is listed on the budget page and can be selected on the overview and projection pages.

### FIN-UC-17: Follow the budget during the month ✅

**Brief description:** The user checks whether their spending is on plan.
**Actors:** User.
**Preconditions:** The user has a budget plan.

**Basic flow**
1. The user opens the budget page; the favorite plan and the current month are selected.
2. For each line, the system shows the amount spent, the budget, a progress bar and the status, next to the percentage of the month elapsed.
3. The system shows the number of lines over budget, and *(planned)* the "Everything else" line.
4. The user can choose another plan or month.

**Alternative flows**
- **A1. No plan:** the system offers to create one, from history if a bank is connected.

**Postconditions:** None (read only).

### FIN-UC-18: Manage savings goals 🔲

**Brief description:** The user sets goals and sees whether their savings are enough to reach them.
**Actors:** User.
**Preconditions:** The user is signed in.

**Basic flow**
1. The user selects "New goal" and enters a name, target amount, optional target date and the amount already saved.
2. The user chooses how progress is measured: contributions they record, or the balance of an account.
3. The system shows progress, the monthly saving needed to meet the date, and whether the current surplus covers all goals.
4. Each month, the review (FIN-UC-23) shows the progress of every goal.

**Alternative flows**
- **A1. Target date in the past, or amount not positive:** refused with a message.
- **A2. Goal reached:** the system congratulates the user and offers to archive it.

**Postconditions:** The goal appears on the goals page and in the monthly review.

### FIN-UC-20: Explore the wealth projection ✅

**Brief description:** The user sees how their savings could grow and when they reach their FI target.
**Actors:** User.
**Preconditions:** The user is signed in.

**Basic flow**
1. The user opens the projection page.
2. The system takes the monthly surplus from the effective cashflow, or from the budget plan the user picks.
3. The system draws the balance year by year for the base, pessimistic and optimistic scenarios, with a table.
4. The user can switch to real values and change the assumptions; the chart updates immediately and the assumptions are saved.
5. The user sets an FI target or *(planned, FIN-FR-56)* accepts the suggestion; the system shows the year it's reached in each scenario.

**Alternative flows**
- **A1. Surplus is zero or negative:** the system explains that the projection only grows from returns and points to the budget.

**Special requirements:** The not-financial-advice notice is shown (section 9).
**Postconditions:** The assumptions are saved.

### FIN-UC-23: Do the monthly review 🔲

**Brief description:** A guided review of the month that ended, which closes the product loop.
**Actors:** User (primary), scheduler, email provider.
**Preconditions:** A month has ended and the user has data for it.

**Basic flow**
1. On the 1st, the scheduler syncs all banks, prepares the review and, if enabled, emails the user.
2. The user opens the review from the email or the overview banner.
3. **Categorize:** the system lists uncategorized transactions; the user fixes them and can save rules.
4. **Recurring:** the system lists detected recurring items and new ones; the user confirms them.
5. **Budget results:** the system shows each line's result and suggests changes for lines over budget twice in a row.
6. **What changed:** the system shows the biggest differences from the 3-month average.
7. **Savings:** the system shows the savings rate, goal progress and net worth change.
8. **Next month:** the user accepts or adjusts the suggested plan changes.
9. The system records the review as complete and shows a summary card on the overview.

**Alternative flows**
- **A1. User stops midway:** progress is kept; the banner offers to resume.
- **A2. No bank connected:** steps 3 and 4 are skipped.

**Postconditions:** The review is recorded; next month's plan is confirmed.

### FIN-UC-04: Delete account 🔲

**Brief description:** The user permanently deletes their account and data.
**Actors:** User (primary), Plaid, email provider.
**Preconditions:** The user is signed in.

**Basic flow**
1. In settings, the user selects "Delete account".
2. The system lists what will be deleted and suggests exporting first (FIN-UC-05).
3. The system emails a code; the user enters it to confirm.
4. The system revokes each bank connection at Plaid, deletes all of the user's data, revokes every session and records the event without the email address.
5. The system signs the user out and confirms the deletion by email.

**Alternative flows**
- **A1. Plaid revocation fails:** the deletion continues; the operator retries the revocation later from the recorded event.

**Special requirements:** FIN-NFR-27.
**Postconditions:** The account no longer exists; signing in with the same email creates a new, empty account.

### FIN-UC-05: Export my data 🔲

**Brief description:** The user downloads everything the app stores about them.
**Actors:** User.
**Preconditions:** The user is signed in.

**Basic flow**
1. In settings, the user selects "Download my data" and a format: CSV (transactions) or JSON (everything).
2. The system generates the file and the browser downloads it.

**Alternative flows**
- **A1. Large account:** the file is still generated in under 10 seconds (FIN-NFR-04).

**Special requirements:** FIN-NFR-35.
**Postconditions:** The export is recorded as a security event (FIN-NFR-28).

---

## Appendix B: Traceability matrix

| Feature | Use cases | User stories | Functional requirements | Non-functional requirements | Constraints |
|---|---|---|---|---|---|
| F-01 Passwordless account | UC-01, UC-03 | US-01 | FR-01 to FR-04, FR-08 | NFR-15, NFR-16, NFR-28 | DC-06 |
| F-02 Profile and privacy rights | UC-02, UC-04, UC-05 | US-14, US-15 | FR-05 to FR-07 | NFR-23, NFR-24, NFR-26, NFR-27, NFR-35 | |
| F-03 Bank connections | UC-06 to UC-09 | US-02 to US-04 | FR-10 to FR-17 | NFR-03, NFR-12, NFR-13, NFR-18 | DC-05 |
| F-04 Transactions | UC-10, UC-12 | US-06, US-13 | FR-20 to FR-22, FR-24, FR-32 | NFR-01, NFR-02, NFR-19 | DC-03 |
| F-05 Categorization | UC-11, UC-13, UC-14 | US-05 | FR-23, FR-25 to FR-27 | NFR-07 | |
| F-06 Recurring items and bills | UC-15 | US-16 | FR-28, FR-29, FR-35, FR-36 | | |
| F-07 Budgets | UC-16, UC-17 | US-07, US-08 | FR-37 to FR-42 | NFR-08 | |
| F-08 Goals | UC-18 | US-09 | FR-43, FR-44 | | |
| F-09 Net worth | UC-21 | US-10 | FR-50 to FR-52, FR-57 | | |
| F-10 Projection | UC-19, UC-20 | US-11 | FR-53 to FR-56 | | |
| F-11 Overview | UC-22 | US-06 | FR-60, FR-61 | NFR-01, NFR-05, NFR-06 | DC-01 |
| F-12 Monthly review and insights | UC-23 | US-12 | FR-62, FR-63 | NFR-07 | |
| F-13 Notifications | UC-24, UC-25 | US-04, US-08 | FR-42, FR-64 | NFR-13 | DC-02 |
| F-14 Onboarding | UC-01, UC-06 | US-01, US-16 | FR-65 | NFR-07 | |
| F-15 General behaviour | UC-25 | | FR-70 to FR-75 | NFR-05, NFR-06, NFR-09 | |
| F-16 Performance | | | | NFR-01 to NFR-04, NFR-37 | DC-07 |
| F-17 Security | | | | NFR-15 to NFR-22 | DC-04, DC-06 |
| F-18 Reliability and operations | | | | NFR-10 to NFR-14, NFR-36 | DC-02 |
| F-19 Maintainability | | | | NFR-29 to NFR-33 | DC-01 to DC-04, DC-08 |
| F-20 Subscription and billing | UC-26 | US-17 | FR-80 to FR-86 | NFR-38 | DC-09 |

*Table 2: Traceability matrix. Identifiers are shown without the `FIN-` prefix.*

---

## Appendix C: Models

### C.1 Sign-in sequence (FIN-UC-01)

```mermaid
sequenceDiagram
    actor U as User
    participant F as Frontend
    participant B as Backend
    participant D as PostgreSQL
    participant M as Email provider
    U->>F: Enter email
    F->>B: POST /v1/auth/request-code
    B->>D: Find or create user, store code hash (expires in 10 min)
    B->>M: Send 6-digit code
    M-->>U: Email with the code
    U->>F: Enter the code
    F->>B: POST /v1/auth/verify-code
    B->>D: Lock latest active code, compare in constant time, mark it used
    B->>D: Store refresh token hash
    B-->>F: 200 with user, Set-Cookie access_token (15 min) and refresh_token (30 days)
    Note over F,B: On later requests the SvelteKit hook reads the access cookie<br/>and refreshes silently when it has expired
```
*Figure 8: Sign-in sequence.*

### C.2 Bank sync sequence (FIN-UC-07)

```mermaid
sequenceDiagram
    participant S as Scheduler or webhook (planned)
    actor U as User
    participant B as Backend
    participant P as Plaid
    participant D as PostgreSQL
    alt User selects Sync
        U->>B: POST /v1/plaid/sync
    else Daily job or SYNC_UPDATES_AVAILABLE (planned)
        S->>B: Sync one bank
    end
    loop Each connected bank
        B->>D: Load connection, decrypt access token
        loop Until Plaid has no more pages
            B->>P: /transactions/sync with cursor
            P-->>B: Added, modified, removed, next cursor
        end
        B->>P: /accounts/balance/get
        B->>D: In one database transaction, save accounts and changed transactions, keep user changes, delete removed ones, save cursor, auto-categorize
    end
    B-->>U: Connection state, with an error per failed bank
```
*Figure 9: Bank sync sequence.*

### C.3 Bank connection states (FIN-FR-15, FIN-FR-16)

```mermaid
stateDiagram-v2
    [*] --> Connected: Plaid Link and token exchange
    Connected --> Connected: Sync succeeds
    Connected --> NeedsReconnect: ITEM_LOGIN_REQUIRED or PENDING_EXPIRATION (planned)
    NeedsReconnect --> Connected: Plaid Link in update mode (planned)
    Connected --> SyncError: Other sync failure
    SyncError --> Connected: Next sync succeeds
    Connected --> [*]: Disconnect
    NeedsReconnect --> [*]: Disconnect
    SyncError --> [*]: Disconnect
```
*Figure 10: States of a bank connection.*

### C.4 Monthly review activity (FIN-UC-23)

```mermaid
flowchart TD
    A(["Month ends"]) --> B["Sync all banks"]
    B --> C{"Uncategorized<br/>transactions?"}
    C -- yes --> D["Step 1: categorize,<br/>optionally save rules"]
    C -- no --> E
    D --> E["Step 2: confirm recurring items"]
    E --> F["Step 3: budget results per line"]
    F --> G["Step 4: biggest changes<br/>vs. the 3-month average"]
    G --> H["Step 5: savings rate,<br/>goals, net worth change"]
    H --> I{"Adjust next<br/>month's plan?"}
    I -- yes --> J["Edit plan lines"]
    I -- no --> K
    J --> K["Mark the review complete"]
    K --> L(["Overview shows the summary card"])
```
*Figure 11: Monthly review activity.*

### C.5 Data model today

```mermaid
erDiagram
    USERS ||--o{ TRANSACTIONS : owns
    USERS ||--o{ PLAID_ITEMS : connects
    PLAID_ITEMS ||--o{ PLAID_ACCOUNTS : exposes
    USERS ||--o{ BUDGET_PLANS : creates
    BUDGET_PLANS ||--|{ BUDGET_PLAN_ITEMS : contains
    USERS ||--o| INVESTMENT_SETTINGS : has
    USERS ||--o{ LOGIN_CODES : requests
    USERS ||--o{ REFRESH_TOKENS : holds
    USERS |o--o{ CATEGORIES : "creates (private)"
    CATEGORIES ||--o{ SUBCATEGORIES : groups
    CATEGORIES |o--o{ TRANSACTIONS : classifies
    SUBCATEGORIES |o--o{ TRANSACTIONS : refines
    CATEGORIES |o--o{ BUDGET_PLAN_ITEMS : targets
    TRANSACTIONS {
        text id PK
        text user_id FK
        text source "manual or plaid"
        text flow "income or expense"
        numeric amount
        date date
        text frequency "set for recurring entries"
        text account_id "plaid only"
        boolean is_internal
    }
    PLAID_ITEMS {
        text item_id PK
        text user_id FK
        text access_token "AES-256-GCM"
        text cursor
        timestamptz last_sync_at
    }
```
*Figure 12: Current tables. Recurring entries and one-off manual transactions share the `transactions` table with bank transactions; `frequency` tells them apart. A category with no `user_id` is a shared default; one with a `user_id` is private to that user. `INVESTMENT_SETTINGS` also holds the projection page's FI target, scenarios and inflation.*

### C.6 Data model additions

```mermaid
erDiagram
    USERS ||--o{ CATEGORY_RULES : defines
    CATEGORIES ||--o{ CATEGORY_RULES : "assigned by"
    USERS ||--o{ GOALS : sets
    GOALS ||--o{ GOAL_CONTRIBUTIONS : receives
    PLAID_ACCOUNTS |o--o{ GOALS : "measures"
    USERS ||--o{ MANUAL_ASSETS : declares
    PLAID_ACCOUNTS ||--o{ BALANCE_SNAPSHOTS : "daily balance"
    MANUAL_ASSETS ||--o{ BALANCE_SNAPSHOTS : "value history"
    USERS ||--o| NOTIFICATION_PREFERENCES : chooses
    USERS ||--o{ MONTHLY_REVIEWS : completes
    USERS ||--o{ AUDIT_EVENTS : generates
    USERS ||--o| SUBSCRIPTIONS : "pays with"
    CATEGORY_RULES {
        text id PK
        text user_id FK
        text match_text
        numeric min_amount
        numeric max_amount
        text category_id FK
        text sub_category_id FK
        boolean is_internal
        int priority
    }
    GOALS {
        text id PK
        text user_id FK
        text name
        numeric target_amount
        date target_date
        text account_id FK "optional"
    }
    SUBSCRIPTIONS {
        text user_id PK
        text stripe_customer_id
        text stripe_subscription_id
        text status "trialing, active, past_due, canceled"
        text plan "monthly, yearly"
        timestamptz trial_ends_at
        timestamptz current_period_end
        timestamptz last_event_at "ignores older webhooks"
    }
```
*Figure 13: Planned tables.*

---

## Appendix D: Known issues in the current code

Found while writing this SRS (D-01 to D-09) or while fixing them (D-10 to D-12). All were fixed on 2026-12-06; databases created before then need `apps/backend/sql/migration-009-private-categories-projection-settings.sql`.

| ID | Issue | Requirement | Fix |
|---|---|---|---|
| D-01 | `categories` has no `user_id`: a category one user creates is visible to every user. | FIN-FR-27 | ✅ Created categories belong to their creator. Lists, lookups, plan items, manual transactions, edits and bank auto-categorization only use the defaults and the user's own categories, and a sub-category must belong to the category given with it. Migration 009 gives each existing custom category to the user who uses it (a copy each when several do) and deletes unused ones. |
| D-02 | Settings › "Clear All Income / Clear All Expenses" deletes saved entries on the server with no confirmation, and the card calls it "local demo data". The projection card also says its values are "stored locally", but they're saved on the server. | FIN-FR-71 | ✅ Both buttons and Disconnect ask for confirmation and say what is deleted; the wording is corrected. |
| D-03 | When saving fails, the frontend stores log the error to the console only; the screen keeps showing the unsaved value. | FIN-FR-72 | ✅ A message appears and the last saved value is shown again. Bank connection errors, budget plan errors and category loading failures are shown too. |
| D-04 | The link token doesn't set `transactions.days_requested`, so Plaid returns 90 days of history instead of up to 24 months. | FIN-FR-12 | ✅ Set to 730 for new connections. |
| D-05 | The `budgets` table from the first budgeting version is no longer used by any endpoint. Drop it, or keep it documented as legacy. | — | ✅ Dropped. |
| D-06 | Disconnecting a bank doesn't call Plaid `/item/remove`, so Plaid keeps the connection active (and may keep billing it). | FIN-FR-16 | ✅ Each bank is revoked at Plaid before its data is deleted. |
| D-07 | The FI target and scenario settings on the projection page reset on every visit. | FIN-FR-56 | ✅ Saved with the other projection settings. |
| D-08 | The end-to-end test that checks every endpoint lives outside the repository, and nothing runs the tests automatically. | FIN-NFR-32 | ✅ `apps/backend/tests/api.rs`, run with the other tests by `.github/workflows/ci.yml` on every push and pull request. |
| D-09 | Registration requires a phone number, which no feature uses. | FIN-FR-01, FIN-NFR-24 | ✅ Optional, then removed with migration 0003. |
| D-10 | Registering with an email that already has an account overwrites its name, phone and date of birth before the code is verified, so anyone could change another user's profile. | FIN-FR-01 | ✅ Registering only fills in a profile that is still empty. |
| D-11 | `/v1/auth/register` sends a sign-in code but isn't rate-limited like the other code endpoints, so it could be used to flood someone's inbox. | FIN-NFR-15 | ✅ Shares the 5-per-15-minutes limit. |
| D-12 | Saved projection settings were loaded only on the Expenses and Transactions pages: opening Projection or Settings directly showed the defaults and didn't save changes. If loading failed, the first edit replaced the saved income or expense entries with an empty list. | FIN-FR-56, FIN-FR-72 | ✅ Loaded on every page; when loading fails, saving stays off and the user is told to reload. |
