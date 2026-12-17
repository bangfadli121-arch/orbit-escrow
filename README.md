# OrbitEscrow — Milestone Escrow for Cross-Border Freelance Work on Stellar

**Stellar Hacks: Full Orbit** (submission window 14–29 Dec 2026) ·
$10,000 prize pool paid in XLM · No theme · Judging: working product 30, innovation 25,
market fit 25, code quality 20.

> The client won't pay before the work exists. The freelancer won't work before
> the money exists. OrbitEscrow ends the standoff: the client locks the full
> budget in a Soroban smart contract, split into milestones; the freelancer
> delivers milestone by milestone; and if the client goes silent past the
> review window, the money **auto-releases**. Nobody has to trust anybody first.

**Live demo:** https://bangfadli121-arch.github.io/orbit-escrow/ (Stellar testnet, no backend)

![OrbitEscrow live job board reading job 0 from Stellar testnet](docs/ui.png)

## The problem

Indonesia is one of the world's largest freelance-export markets, and the same
pattern repeats across Southeast Asia, Latin America and Africa: a client in
another country, a freelancer they have never met, and a payment standoff.
Platforms solve it by holding the money — and charging 10–20% for the privilege,
plus payout delays and frozen-account risk. Direct deals solve it with trust,
which fails exactly when it matters: the client ghosts after delivery, or the
freelancer disappears after the deposit.

OrbitEscrow is the escrow without the platform. One Soroban contract holds the
budget and enforces the rules both sides agreed to, for a fraction of a cent in
fees, with settlement in seconds on the same Stellar rails already used for
cross-border payouts.

## How it works

1. **Create** — the client defines the freelancer, an optional neutral arbiter,
   1–10 milestones with amounts, a review window, and a job deadline.
2. **Fund** — the client locks the full budget (native XLM via the Stellar
   Asset Contract, or any Soroban token) in the contract. The freelancer can
   verify on-chain that the money is real before starting.
3. **Submit** — the freelancer marks a milestone delivered, with a note linking
   the work (URL or content hash). The review clock starts.
4. **Release** — three paths, whichever comes first:
   - **Approve:** the client approves and the milestone pays out instantly.
   - **Auto-release:** the client neither approves nor disputes inside the
     review window, so the freelancer claims it. Ghosting cannot trap earned money.
   - **Arbiter split:** either side disputes; the arbiter splits the milestone
     by percentage between freelancer and client.
5. **Refund** — past the deadline, milestones that were never submitted return
   to the client. Submitted or disputed milestones are **never** refundable, so
   a client cannot take the work and the money too.

## Live deployment (Stellar testnet, 17 Dec 2026)

| Item | Value |
|---|---|
| Contract ID | `CB3BDIL3AMQH3DHO6FKOOHRM2FLG7GXZASKA3HCRR2N6FJNDI4JCME7F` |
| Explorer | https://stellar.expert/explorer/testnet/contract/CB3BDIL3AMQH3DHO6FKOOHRM2FLG7GXZASKA3HCRR2N6FJNDI4JCME7F |
| WASM hash | `5fb55cd5fa1925ac9094c31105a7785ad6ac59974635cbd5eeffb5abc6b11808` |
| Upload tx | `2cbfeaddbf5aba888b06e4a213dc35160297c39bfc4303794ba90b69a982cd59` |
| Create tx | `f21bfd569d47d4e788b50b228b9736084f4f5c11fb78f7a996b9f4cea12202e9` |
| Token | Native XLM (Stellar Asset Contract `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`) |
| Network | Stellar testnet (free — no mainnet funds used) |
| Web app | https://bangfadli121-arch.github.io/orbit-escrow/ |

## Demo evidence (verified on-chain)

Two jobs were run end-to-end on testnet, exercising **every** payout path.
Balances were read from Horizon before and after each payout.

**Job 0 — “Landing page for a Jakarta coffee brand”**, 10 XLM in 3 milestones
(5 + 3 + 2), 45-second review window:

| Step | Tx hash | Verified result |
|---|---|---|
| Create job | `8884a3e69c5d6ca4726020af9242d943feacf1e2bfa5fba5046305edf2150175` | Job 0 created |
| Fund (lock 10 XLM) | `a22ae726b7f472bcf48dbbf048ac3422e2a666ac52afe6eb7b68861ecfb59a7f` | Escrow locked = 10 XLM |
| Submit milestone 1 | `d949c9d297c8ee3bcde812140a73209a90d676abad8e8501b610a82d738ae84a` | Status SUBMITTED |
| **Approve** | `f9c24f51359aaff823dfbbb26cbcbdcbc3e18d951597dd92cda557d451c7c0e0` | Freelancer **+5.0000000 XLM exactly** |
| Submit milestone 2 | `426bbf34a9bf9ca4c1822eb755fcb26ce3e7ec9bfd5010dcb01aa2d1e197d70c` | Review clock started |
| **Auto-release claim** (client silent) | `8f207d5456b95e0603ec85fefeb302b7b379ab79c230f39f3609d3a3eb7c89fd` | Freelancer **+2.9989539 XLM** (3 XLM minus claim tx fee) |
| Submit milestone 3 | `f14aac6c80d8db2a305f926c606310efc66e509cbaaf8756bdb2d3349bff0811` | Status SUBMITTED |
| Dispute (client) | `2f7e64644230046bec6d0dc164d0f2f1dc970ee5dd77d94cab4f65fdaabccbba` | Status DISPUTED |
| **Arbiter split 70/30** | `7772d79e0e1d4a89dd3d9a310fc60b6b2aa42998ff0987de11b9d36ecc3d178e` | Freelancer **+1.4000000**, client **+0.6000000 XLM exactly** |

Final job 0 state: paid out 9.4 XLM, returned 0.6 XLM, escrow locked **0**.

**Job 1 — “Logo refresh (client will go quiet)”**, 8 XLM in 2 milestones,
deadline 150 seconds, nothing submitted:

| Step | Tx hash | Verified result |
|---|---|---|
| Create job | `c0289ced3fad97f9956a8953ddee73b9c227f8c876335660f5744cfa1bdbdf42` | Job 1 created |
| Fund (lock 8 XLM) | `ec77a6b3a9be5118b0f4624f44ab191b957cef454879b5e4dbae96f091e5e776` | Escrow locked = 8 XLM |
| **Refund expired** | `2ed569abfc71d5252bdfe20713a8acf114e6c0a6eaa79f0a8acd2f3d1ba6bd60` | Client **+7.9989738 XLM** (8 XLM minus refund tx fee) |

Full machine-readable log: [`scripts/demo.json`](scripts/demo.json) ·
deployment record: [`scripts/deployment.json`](scripts/deployment.json).

Demo accounts (testnet only): client
`GAKXHLBQSLIINUS445QLZ2EL7ZI2CPD7E6MNMPKMJ3A2TLZTWEX2LWTE`, freelancer
`GCD5N2OYQAWFZA3EY2U6BUHGO3KFT5PVVRX6SHZCYBQNR5QCZFJ2R7MU`, arbiter
`GCW4FNIPGN5R75AOXDBGA7SWOO6EDOTF2TC6QSWGX2PCFOKNUO5OGZTZ`.

## Contract API

| Function | Who | Description |
|---|---|---|
| `create_job(client, freelancer, arbiter, token, title, milestone_titles, milestone_amounts, review_window_secs, deadline) -> u32` | Client | Create a job, returns its id. Arbiter may be `None`. |
| `fund(job_id)` | Client | Lock the full budget in escrow (once). |
| `cancel_unfunded(job_id)` | Client | Cancel a job that was never funded. |
| `submit_milestone(job_id, milestone, note)` | Freelancer | Mark delivered; starts the review window. |
| `approve(job_id, milestone)` | Client | Pay a submitted milestone immediately. |
| `claim_after_review_window(job_id, milestone)` | Freelancer | Auto-release after client silence. |
| `dispute(job_id, milestone, caller)` | Client or freelancer | Escalate to the arbiter; freezes the milestone. |
| `resolve_dispute(job_id, milestone, freelancer_bps)` | Arbiter | Split by basis points (0–10,000). |
| `refund_expired(job_id) -> i128` | Client | After the deadline, reclaim never-submitted milestones. |
| `get_job / get_milestones / get_milestone / job_count / escrow_locked / claimable_at` | Anyone | Read-only views. |

Milestone states: `PENDING → SUBMITTED → PAID | DISPUTED → RESOLVED`, or
`PENDING → REFUNDED` after expiry. Events (`#[contractevent]`): `JobCreated`,
`JobFunded`, `MilestoneSubmitted`, `MilestonePaid` (with `via` = approved /
auto-release / arbiter), `MilestoneDisputed`, `DisputeResolved`,
`ExpiredRefunded`, `JobCancelled`.

Design choices worth noting:

- **Auth is role-based, not caller-supplied.** `approve` requires the stored
  client's signature, `submit_milestone` the stored freelancer's, and so on —
  there is no address parameter to spoof. Only `dispute` takes a caller, and it
  is checked against the two parties.
- **Submitted work cannot be clawed back.** `refund_expired` only touches
  `PENDING` milestones; a submitted milestone stays claimable even after the
  deadline, and a disputed one stays frozen for the arbiter.
- **One contract, many jobs.** Jobs and milestones live in persistent storage
  with TTL extension on every write, so a long job cannot be archived away
  mid-flight.
- **Token-agnostic.** The escrow token is chosen per job, so the same contract
  works for XLM today and USDC (the stablecoin freelancers actually invoice in)
  tomorrow.

## Project structure

```
contracts/orbit-escrow/
  src/lib.rs     Contract: jobs, milestones, escrow, auto-release, disputes, events
  src/test.rs    5 host-side tests (approve, auto-release, refund, dispute, validation)
web/             Static web app (no build step)
  index.html     UI: live job board, milestone timeline, wallet actions, create job
  app.js         Stellar SDK 17 via CDN, Freighter + testnet secret-key signing
scripts/         Node tooling (@stellar/stellar-sdk 17)
  deploy.mjs     Upload WASM + create contract, writes deployment.json
  demo.mjs       Full end-to-end demo (all 4 payout paths), writes demo.json
  lib.mjs        Shared helpers (signing via stellar CLI identities)
```

## Run it

Prerequisites: Rust 1.84+ with the `wasm32v1-none` target, the
[stellar CLI](https://developers.stellar.org/docs/tools/cli), Node 20+.

```sh
# Contract tests (host-side, no network)
cargo test -p orbit-escrow
# 5 passed: happy_path_approve_pays_exact_milestone,
# auto_release_after_silent_review_window, refund_expired_returns_only_unsubmitted,
# dispute_split_by_arbiter, validation_and_cancel_unfunded

# Build the WASM
stellar contract build
# -> target/wasm32v1-none/release/orbit_escrow.wasm

# Frontend: serve the static page (any static host works)
cd web && python3 -m http.server 8000
# open http://localhost:8000 — job board reads testnet live;
# connect Freighter (testnet) or a testnet secret key to act
```

Fund a testnet account at https://friendbot.stellar.org (or `stellar keys fund`).

## Reproduce the demo

```sh
# Identities expected by the scripts (testnet, friendbot-funded):
stellar keys generate orbit-client    && stellar keys fund orbit-client    --network testnet
stellar keys generate orbit-freelancer && stellar keys fund orbit-freelancer --network testnet
stellar keys generate orbit-arbiter   && stellar keys fund orbit-arbiter   --network testnet

cd scripts && npm install
node deploy.mjs   # deploys a fresh contract, writes deployment.json
node demo.mjs     # runs both demo jobs (~3 min), writes demo.json
```

The demo waits out a real 45-second review window and a real job deadline, so
the auto-release and refund paths are proven against ledger time, not mocked.

## Roadmap

- **USDC jobs + fiat off-ramp links** — invoice in the currency freelancers
  actually budget in; one tap from payout to local cash-out partners.
- **Arbiter marketplace** — opt-in reputable arbiters with on-chain track
  records and a small, transparent arbitration fee taken from the disputed
  milestone only.
- **Deliverable commitments** — hash-locked submissions (commit the hash at
  job start, reveal at delivery) so "what was delivered" is never arguable.
- **Reputation receipts** — completed jobs mint a non-transferable receipt the
  freelancer can show the next client: portable proof of paid work.
- **Mainnet + wallet polish** — Freighter-first flow, SEP-7 payment links so a
  client can fund a job from a single shared link.

## Licence

MIT. Built during Stellar Hacks: Full Orbit (14–29 Dec 2026) on Stellar
testnet; no mainnet funds were used.
