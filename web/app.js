// OrbitEscrow web app — Stellar testnet.
// Static page, no build step. Talks to Soroban RPC directly.
import * as StellarSdk from "https://cdn.jsdelivr.net/npm/@stellar/stellar-sdk@17.5.0/+esm";

const CONTRACT_ID = "CB3BDIL3AMQH3DHO6FKOOHRM2FLG7GXZASKA3HCRR2N6FJNDI4JCME7F";
const RPC_URL = "https://soroban-testnet.stellar.org";
const SAC = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC"; // native XLM
const READ_SOURCE = "GAKXHLBQSLIINUS445QLZ2EL7ZI2CPD7E6MNMPKMJ3A2TLZTWEX2LWTE"; // any funded testnet account, for simulations
const NETWORK = StellarSdk.Networks.TESTNET;

const server = new StellarSdk.rpc.Server(RPC_URL);
const $ = (id) => document.getElementById(id);
const logEl = $("log");
let wallet = null; // { publicKey, sign(tx) }

const STATUS = ["PENDING", "SUBMITTED", "PAID", "DISPUTED", "REFUNDED", "RESOLVED"];
const STATUS_CLASS = ["pending", "submitted", "paid", "disputed", "refunded", "resolved"];

function log(msg) {
  logEl.textContent += msg + "\n";
  logEl.scrollTop = logEl.scrollHeight;
}
const esc = (s) =>
  String(s).replace(/[&<>"']/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch]));
const short = (s) => (s ? s.slice(0, 6) + "…" + s.slice(-4) : "—");
const xlm = (stroops) => (Number(stroops) / 10_000_000).toLocaleString(undefined, { maximumFractionDigits: 7 });
const u32 = (n) => StellarSdk.nativeToScVal(n, { type: "u32" });
const u64 = (n) => StellarSdk.nativeToScVal(BigInt(n), { type: "u64" });
const i128 = (n) => StellarSdk.nativeToScVal(BigInt(n), { type: "i128" });
const str = (s) => StellarSdk.nativeToScVal(s, { type: "string" });
const addrScVal = (pub) => new StellarSdk.Address(pub).toScVal();
const vec = (items) => StellarSdk.xdr.ScVal.scvVec(items);
const explorerTx = (h) => `https://stellar.expert/explorer/testnet/tx/${h}`;
const fmtDate = (sec) => new Date(Number(sec) * 1000).toLocaleString();

async function simulate(fn, args, sourcePub = READ_SOURCE) {
  const account = await server.getAccount(sourcePub);
  let tx = new StellarSdk.TransactionBuilder(account, {
    fee: "100000",
    networkPassphrase: NETWORK,
  })
    .addOperation(
      StellarSdk.Operation.invokeContractFunction({ contract: CONTRACT_ID, function: fn, args }),
    )
    .setTimeout(60)
    .build();
  tx = await server.prepareTransaction(tx);
  const sim = await server.simulateTransaction(tx);
  if (sim.error) throw new Error(`simulate ${fn}: ${sim.error}`);
  return StellarSdk.scValToNative(sim.result.retval);
}

async function invoke(fn, args, label) {
  if (!wallet) throw new Error("Connect a wallet first.");
  const account = await server.getAccount(wallet.publicKey);
  const tx = new StellarSdk.TransactionBuilder(account, {
    fee: "1000000",
    networkPassphrase: NETWORK,
  })
    .addOperation(
      StellarSdk.Operation.invokeContractFunction({ contract: CONTRACT_ID, function: fn, args }),
    )
    .setTimeout(300)
    .build();
  const prepared = await server.prepareTransaction(tx);
  const signed = await wallet.sign(prepared);
  const sent = await server.sendTransaction(signed);
  if (sent.status === "ERROR") throw new Error(`${label}: send failed ${JSON.stringify(sent.errorResult)}`);
  log(`${label}: sent ${sent.hash}`);
  for (let i = 0; i < 40; i++) {
    const res = await server.getTransaction(sent.hash);
    if (res.status === "SUCCESS") {
      log(`${label}: SUCCESS — ${explorerTx(sent.hash)}`);
      return sent.hash;
    }
    if (res.status === "FAILED") throw new Error(`${label}: tx FAILED ${sent.hash}`);
    await new Promise((r) => setTimeout(r, 3000));
  }
  throw new Error(`${label}: timed out waiting for ${sent.hash}`);
}

async function refresh() {
  const jobId = Number($("jobId").value || 0);
  $("contractId").textContent = CONTRACT_ID;
  $("footerContract").textContent = CONTRACT_ID;
  $("explorerLink").href = `https://stellar.expert/explorer/testnet/contract/${CONTRACT_ID}`;
  try {
    const [job, milestones, locked, count] = await Promise.all([
      simulate("get_job", [u32(jobId)]),
      simulate("get_milestones", [u32(jobId)]),
      simulate("escrow_locked", [u32(jobId)]),
      simulate("job_count", []),
    ]);
    const state = job.cancelled ? "CANCELLED" : !job.funded ? "UNFUNDED" : BigInt(locked) === 0n ? "SETTLED — escrow empty" : "FUNDED — escrow locked";
    $("jobState").innerHTML = `
      <table>
        <tr><th>Job</th><td><b>${esc(job.title)}</b> <span class="muted">(#${jobId} of ${count})</span></td></tr>
        <tr><th>Client</th><td class="mono">${esc(job.client)}</td></tr>
        <tr><th>Freelancer</th><td class="mono">${esc(job.freelancer)}</td></tr>
        <tr><th>Arbiter</th><td class="mono">${job.arbiter ? esc(job.arbiter) : "none"}</td></tr>
        <tr><th>Status</th><td><span class="pill ${job.funded && !job.cancelled ? "paid" : "pending"}">${state}</span></td></tr>
        <tr><th>Review window</th><td>${Number(job.review_window_secs).toLocaleString()} seconds of client silence = auto-release</td></tr>
        <tr><th>Deadline</th><td>${fmtDate(job.deadline)}</td></tr>
      </table>`;
    $("stats").innerHTML = `
      <div class="stat"><b>${xlm(job.total)} XLM</b><span>job budget</span></div>
      <div class="stat"><b>${xlm(locked)} XLM</b><span>still in escrow</span></div>
      <div class="stat"><b>${xlm(job.paid_out)} XLM</b><span>paid to freelancer</span></div>
      <div class="stat"><b>${xlm(job.refunded)} XLM</b><span>returned to client</span></div>`;
    $("milestones").innerHTML = milestones
      .map((m, i) => {
        const st = Number(m.status);
        const extra = [
          m.submitted_at && Number(m.submitted_at) > 0 ? `submitted ${fmtDate(m.submitted_at)}` : "",
          m.note ? `note: ${esc(m.note)}` : "",
        ].filter(Boolean).join(" · ");
        return `<div class="ms ${STATUS_CLASS[st]}">
          <div class="dot">${i + 1}</div>
          <div class="ms-body">
            <div class="ms-head"><b>${esc(m.title)}</b>
              <span class="pill ${STATUS_CLASS[st]}">${STATUS[st]}</span>
              <span class="ms-amt">${xlm(m.amount)} XLM</span></div>
            ${extra ? `<div class="muted">${extra}</div>` : ""}
          </div>
        </div>`;
      })
      .join("");
    log(`Refreshed job ${jobId}: ${milestones.length} milestones, ${xlm(locked)} XLM locked.`);
  } catch (e) {
    $("jobState").innerHTML = `<p class="warn">Could not load job ${jobId}: ${esc(e.message)}</p>`;
    $("stats").innerHTML = "";
    $("milestones").innerHTML = "<p class='muted'>—</p>";
    log(`Refresh failed: ${e.message}`);
  }
}

function setWallet(pub, signFn, label) {
  wallet = { publicKey: pub, sign: signFn };
  $("walletStatus").textContent = `Connected: ${short(pub)} (${label})`;
  document.querySelectorAll("[data-act]").forEach((b) => (b.disabled = false));
  $("createBtn").disabled = false;
  log(`Wallet connected: ${pub} (${label})`);
}

$("connectBtn").addEventListener("click", async () => {
  try {
    if (!window.freighterApi) {
      log("Freighter not detected. Install Freighter or paste a testnet secret key below.");
      return;
    }
    const pub = await window.freighterApi.getPublicKey();
    setWallet(pub, async (tx) => {
      const signedXdr = await window.freighterApi.signTransaction(tx.toXDR(), {
        networkPassphrase: NETWORK,
        address: pub,
      });
      return StellarSdk.TransactionBuilder.fromXDR(signedXdr, NETWORK);
    }, "Freighter");
  } catch (e) {
    log(`Freighter connect failed: ${e.message}`);
  }
});

$("secretInput").addEventListener("change", () => {
  const secret = $("secretInput").value.trim();
  if (!secret) return;
  try {
    const kp = StellarSdk.Keypair.fromSecret(secret);
    setWallet(kp.publicKey(), async (tx) => {
      tx.sign(kp);
      return tx;
    }, "testnet secret key — never use a mainnet key here");
    log("WARNING: secret key entered. Use testnet keys only.");
  } catch (e) {
    log(`Invalid secret key: ${e.message}`);
  }
});

$("refreshBtn").addEventListener("click", refresh);
$("jobId").addEventListener("change", refresh);

const ACTIONS = {
  fund: (jobId) => ["fund", [u32(jobId)], `fund job ${jobId}`],
  submit: (jobId, ms) => [
    "submit_milestone",
    [u32(jobId), u32(ms), str($("noteInput").value.trim() || "Delivered")],
    `submit job ${jobId} milestone ${ms}`,
  ],
  approve: (jobId, ms) => ["approve", [u32(jobId), u32(ms)], `approve job ${jobId} milestone ${ms}`],
  claim: (jobId, ms) => [
    "claim_after_review_window",
    [u32(jobId), u32(ms)],
    `claim auto-release job ${jobId} milestone ${ms}`,
  ],
  dispute: (jobId, ms) => [
    "dispute",
    [u32(jobId), u32(ms), addrScVal(wallet.publicKey)],
    `dispute job ${jobId} milestone ${ms}`,
  ],
  resolve: (jobId, ms) => [
    "resolve_dispute",
    [u32(jobId), u32(ms), u32(Math.round(Number($("bpsInput").value || 70) * 100))],
    `resolve job ${jobId} milestone ${ms}`,
  ],
  refund: (jobId) => ["refund_expired", [u32(jobId)], `refund expired job ${jobId}`],
};

document.querySelectorAll("[data-act]").forEach((btn) => {
  btn.addEventListener("click", async () => {
    const jobId = Number($("jobId").value || 0);
    const ms = Number($("msIdx").value || 0);
    try {
      const [fn, args, label] = ACTIONS[btn.dataset.act](jobId, ms);
      await invoke(fn, args, label);
      await refresh();
    } catch (e) {
      log(`Action failed: ${e.message}`);
    }
  });
});

$("createBtn").addEventListener("click", async () => {
  try {
    const freelancer = $("newFreelancer").value.trim();
    const arbiter = $("newArbiter").value.trim();
    const lines = $("newMilestones").value.split("\n").map((l) => l.trim()).filter(Boolean);
    const titles = [];
    const amounts = [];
    for (const line of lines) {
      const [title, amt] = line.split("|").map((s) => s.trim());
      if (!title || !amt) throw new Error(`Bad milestone line: "${line}" (use Title | XLM)`);
      titles.push(str(title));
      amounts.push(i128(BigInt(Math.round(Number(amt) * 10_000_000))));
    }
    const deadline = Math.floor(Date.now() / 1000) + Number($("newDays").value || 14) * 86_400;
    const hash = await invoke(
      "create_job",
      [
        addrScVal(wallet.publicKey),
        addrScVal(freelancer),
        arbiter ? addrScVal(arbiter) : StellarSdk.xdr.ScVal.scvVoid(),
        addrScVal(SAC),
        str($("newTitle").value.trim() || "Untitled job"),
        vec(titles),
        vec(amounts),
        u64(Number($("newReview").value || 86400)),
        u64(deadline),
      ],
      "create job",
    );
    const count = await simulate("job_count", []);
    $("jobId").value = Number(count) - 1;
    log(`Created job ${Number(count) - 1} (tx ${hash}). Now fund it as the client.`);
    await refresh();
  } catch (e) {
    log(`Create failed: ${e.message}`);
  }
});

refresh();
