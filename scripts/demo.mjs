// End-to-end OrbitEscrow demo on Stellar testnet. Exercises every payout
// path with real transactions and verifies balances via Horizon:
//   Job A: create + fund -> submit -> approve (exact +5 XLM to freelancer)
//          submit -> client silent -> auto-release claim (+3 XLM)
//          submit -> dispute -> arbiter split 70/30 (+1.4 / +0.6 XLM)
//   Job B: create + fund -> deadline passes unsubmitted -> client refund (+8)
// Writes scripts/demo.json (tx hashes + verified balances, no secrets).
import fs from "node:fs";
import path from "node:path";
import {
  PROJECT_ROOT,
  SAC,
  getServer,
  getKeypair,
  makeClient,
  xlmBalance,
  addr,
  u32,
  u64,
  i128,
  str,
  vec,
  bigIntJson,
  sleep,
} from "./lib.mjs";

const XLM = 10_000_000n;
const REVIEW_SECS = 45;
const deployment = JSON.parse(
  fs.readFileSync(path.join(PROJECT_ROOT, "scripts", "deployment.json"), "utf8"),
);
const server = getServer();
const clientKp = getKeypair("orbit-client");
const freelancerKp = getKeypair("orbit-freelancer");
const arbiterKp = getKeypair("orbit-arbiter");
const c = makeClient(server, deployment.contractId, clientKp.publicKey());

const results = {
  contractId: deployment.contractId,
  accounts: {
    client: clientKp.publicKey(),
    freelancer: freelancerKp.publicKey(),
    arbiter: arbiterKp.publicKey(),
  },
  steps: {},
};
const now = () => Math.floor(Date.now() / 1000);
async function balances() {
  return {
    client: await xlmBalance(clientKp.publicKey()),
    freelancer: await xlmBalance(freelancerKp.publicKey()),
  };
}

results.balancesStart = await balances();
console.log("balances start:", results.balancesStart);

// ---- Job A: the full happy + ghosting + dispute story ----
const jobADeadline = now() + 3600;
let hash = await c.invoke(
  clientKp,
  "create_job",
  [
    addr(clientKp),
    addr(freelancerKp),
    addr(arbiterKp),
    addr(SAC),
    str("Landing page for a Jakarta coffee brand"),
    vec([str("Design mockups"), str("Build API"), str("Launch + docs")]),
    vec([i128(5n * XLM), i128(3n * XLM), i128(2n * XLM)]),
    u64(REVIEW_SECS),
    u64(jobADeadline),
  ],
  "create_job A",
);
const jobA = Number(await c.simulate("job_count", [])) - 1;
results.steps.create_job_a = { tx: hash, jobId: jobA, totalXlm: "10", milestonesXlm: [5, 3, 2] };

hash = await c.invoke(clientKp, "fund", [u32(jobA)], "fund A (lock 10 XLM)");
results.steps.fund_a = { tx: hash, escrowLockedStroops: await c.simulate("escrow_locked", [u32(jobA)]) };

// ---- Job B: will expire unsubmitted (deadline ~150s out) ----
const jobBDeadline = now() + 150;
hash = await c.invoke(
  clientKp,
  "create_job",
  [
    addr(clientKp),
    addr(freelancerKp),
    addr(arbiterKp),
    addr(SAC),
    str("Logo refresh (client will go quiet)"),
    vec([str("Concepts"), str("Final files")]),
    vec([i128(4n * XLM), i128(4n * XLM)]),
    u64(REVIEW_SECS),
    u64(jobBDeadline),
  ],
  "create_job B",
);
const jobB = Number(await c.simulate("job_count", [])) - 1;
results.steps.create_job_b = { tx: hash, jobId: jobB, totalXlm: "8", deadline: jobBDeadline };
hash = await c.invoke(clientKp, "fund", [u32(jobB)], "fund B (lock 8 XLM)");
results.steps.fund_b = { tx: hash };

// ---- A0: submit + client approve ----
hash = await c.invoke(
  freelancerKp,
  "submit_milestone",
  [u32(jobA), u32(0), str("Mockups: figma.com/file/orbit-demo")],
  "submit A0",
);
results.steps.submit_a0 = { tx: hash };
const beforeApprove = await balances();
hash = await c.invoke(clientKp, "approve", [u32(jobA), u32(0)], "approve A0 (+5 XLM)");
await sleep(4000);
const afterApprove = await balances();
results.steps.approve_a0 = {
  tx: hash,
  freelancerBefore: beforeApprove.freelancer,
  freelancerAfter: afterApprove.freelancer,
  freelancerDeltaXlm: (Number(afterApprove.freelancer) - Number(beforeApprove.freelancer)).toFixed(7),
};
console.log("approve delta (expect 5.0000000):", results.steps.approve_a0.freelancerDeltaXlm);

// ---- A1: submit, client silent, auto-release ----
hash = await c.invoke(
  freelancerKp,
  "submit_milestone",
  [u32(jobA), u32(1), str("API live: github.com/example/coffee-api")],
  "submit A1",
);
const claimableAt = Number(await c.simulate("claimable_at", [u32(jobA), u32(1)]));
results.steps.submit_a1 = { tx: hash, claimableAt };
const waitClaim = Math.max(0, claimableAt - now() + 6);
console.log(`waiting ${waitClaim}s for review window to lapse (client silent)...`);
await sleep(waitClaim * 1000);
const beforeClaim = await balances();
hash = await c.invoke(
  freelancerKp,
  "claim_after_review_window",
  [u32(jobA), u32(1)],
  "claim A1 auto-release (+3 XLM)",
);
await sleep(4000);
const afterClaim = await balances();
results.steps.claim_a1 = {
  tx: hash,
  freelancerBefore: beforeClaim.freelancer,
  freelancerAfter: afterClaim.freelancer,
  freelancerDeltaXlm: (Number(afterClaim.freelancer) - Number(beforeClaim.freelancer)).toFixed(7),
  note: "3 XLM minus the claim tx fee paid by the freelancer",
};
console.log("auto-release delta (expect ~3 minus fee):", results.steps.claim_a1.freelancerDeltaXlm);

// ---- A2: submit, dispute, arbiter splits 70/30 ----
hash = await c.invoke(
  freelancerKp,
  "submit_milestone",
  [u32(jobA), u32(2), str("Site launched, docs in repo")],
  "submit A2",
);
results.steps.submit_a2 = { tx: hash };
hash = await c.invoke(
  clientKp,
  "dispute",
  [u32(jobA), u32(2), addr(clientKp)],
  "dispute A2 (client)",
);
results.steps.dispute_a2 = { tx: hash };
const beforeResolve = await balances();
hash = await c.invoke(
  arbiterKp,
  "resolve_dispute",
  [u32(jobA), u32(2), u32(7000)],
  "resolve A2 70/30",
);
await sleep(4000);
const afterResolve = await balances();
results.steps.resolve_a2 = {
  tx: hash,
  freelancerDeltaXlm: (Number(afterResolve.freelancer) - Number(beforeResolve.freelancer)).toFixed(7),
  clientDeltaXlm: (Number(afterResolve.client) - Number(beforeResolve.client)).toFixed(7),
  note: "expect freelancer +1.4000000, client +0.6000000 (neither pays this tx fee)",
};
console.log("resolve deltas:", results.steps.resolve_a2);

// ---- Job A final state ----
results.jobA = await c.simulate("get_job", [u32(jobA)]);
results.milestonesA = await c.simulate("get_milestones", [u32(jobA)]);
results.escrowLockedA = await c.simulate("escrow_locked", [u32(jobA)]);
console.log("job A locked (expect 0):", results.escrowLockedA.toString());

// ---- Job B: wait for deadline, refund unsubmitted ----
const waitRefund = Math.max(0, jobBDeadline - now() + 6);
console.log(`waiting ${waitRefund}s for job B deadline...`);
await sleep(waitRefund * 1000);
const beforeRefund = await balances();
hash = await c.invoke(clientKp, "refund_expired", [u32(jobB)], "refund B (+8 XLM)");
await sleep(4000);
const afterRefund = await balances();
results.steps.refund_b = {
  tx: hash,
  clientBefore: beforeRefund.client,
  clientAfter: afterRefund.client,
  clientDeltaXlm: (Number(afterRefund.client) - Number(beforeRefund.client)).toFixed(7),
  note: "8 XLM minus the refund tx fee paid by the client",
};
console.log("refund delta (expect ~8 minus fee):", results.steps.refund_b.clientDeltaXlm);
results.jobB = await c.simulate("get_job", [u32(jobB)]);
results.milestonesB = await c.simulate("get_milestones", [u32(jobB)]);
results.balancesEnd = await balances();
results.finishedAt = new Date().toISOString();

fs.writeFileSync(
  path.join(PROJECT_ROOT, "scripts", "demo.json"),
  JSON.stringify(results, bigIntJson, 2),
);
console.log("wrote scripts/demo.json");
console.log(JSON.stringify(results.steps, bigIntJson, 2));
