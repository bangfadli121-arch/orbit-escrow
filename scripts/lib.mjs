// Shared helpers for OrbitEscrow Stellar testnet scripts.
// Secrets are read at runtime from the stellar CLI identity store
// (`stellar keys secret <name>`) and never written to disk or logs.
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import path from "node:path";
import * as StellarSdk from "@stellar/stellar-sdk";

export const RPC_URL = "https://soroban-testnet.stellar.org";
export const HORIZON_URL = "https://horizon-testnet.stellar.org";
// Native XLM Stellar Asset Contract on testnet.
export const SAC = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";
export const PROJECT_ROOT = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
);
// Reuse the stellar CLI binary already installed for the sibling project.
export const STELLAR_CLI =
  process.env.STELLAR_CLI ||
  path.join(PROJECT_ROOT, "..", "stellar-hacks-full-orbit", "tools", "stellar");

export function getServer() {
  return new StellarSdk.rpc.Server(RPC_URL);
}

export function getKeypair(name) {
  const secret = execFileSync(STELLAR_CLI, ["keys", "secret", name], {
    encoding: "utf8",
  }).trim();
  return StellarSdk.Keypair.fromSecret(secret);
}

export async function waitForTx(server, hash, label, timeoutMs = 120000) {
  const start = Date.now();
  for (;;) {
    const res = await server.getTransaction(hash);
    if (res.status === "SUCCESS") return res;
    if (res.status === "FAILED") {
      throw new Error(`${label} tx ${hash} FAILED`);
    }
    if (Date.now() - start > timeoutMs) {
      throw new Error(`${label} tx ${hash} timed out (still ${res.status})`);
    }
    await new Promise((r) => setTimeout(r, 3000));
  }
}

export async function submitTx(server, tx, keypair, label) {
  const prepared = await server.prepareTransaction(tx);
  prepared.sign(keypair);
  const sent = await server.sendTransaction(prepared);
  if (sent.status === "ERROR") {
    throw new Error(
      `${label} sendTransaction ERROR: ${JSON.stringify(sent.errorResult).slice(0, 500)}`,
    );
  }
  console.log(`${label}: sent ${sent.hash} (status ${sent.status})`);
  const res = await waitForTx(server, sent.hash, label);
  console.log(`${label}: SUCCESS ${sent.hash}`);
  return { hash: sent.hash, result: res };
}

export const addr = (kpOrPub) =>
  new StellarSdk.Address(
    typeof kpOrPub === "string" ? kpOrPub : kpOrPub.publicKey(),
  ).toScVal();
export const u32 = (n) => StellarSdk.nativeToScVal(n, { type: "u32" });
export const u64 = (n) => StellarSdk.nativeToScVal(BigInt(n), { type: "u64" });
export const i128 = (n) => StellarSdk.nativeToScVal(BigInt(n), { type: "i128" });
export const str = (s) => StellarSdk.nativeToScVal(s, { type: "string" });
export const vec = (items) => StellarSdk.xdr.ScVal.scvVec(items);
export const someAddr = (kpOrPub) => addr(kpOrPub); // Option<Address>: Some = the value itself
export const none = () => StellarSdk.xdr.ScVal.scvVoid();

export function makeClient(server, contractId, readSourcePub) {
  async function simulate(fn, args) {
    const account = await server.getAccount(readSourcePub);
    let tx = new StellarSdk.TransactionBuilder(account, {
      fee: "100000",
      networkPassphrase: StellarSdk.Networks.TESTNET,
    })
      .addOperation(
        StellarSdk.Operation.invokeContractFunction({
          contract: contractId,
          function: fn,
          args,
        }),
      )
      .setTimeout(60)
      .build();
    tx = await server.prepareTransaction(tx);
    const sim = await server.simulateTransaction(tx);
    if (sim.error) throw new Error(`simulate ${fn} failed: ${sim.error}`);
    return StellarSdk.scValToNative(sim.result.retval);
  }
  async function invoke(signer, fn, args, label) {
    const account = await server.getAccount(signer.publicKey());
    const tx = new StellarSdk.TransactionBuilder(account, {
      fee: "1000000",
      networkPassphrase: StellarSdk.Networks.TESTNET,
    })
      .addOperation(
        StellarSdk.Operation.invokeContractFunction({
          contract: contractId,
          function: fn,
          args,
        }),
      )
      .setTimeout(300)
      .build();
    const { hash } = await submitTx(server, tx, signer, label);
    return hash;
  }
  return { simulate, invoke };
}

export async function xlmBalance(pubkey) {
  const r = await fetch(`${HORIZON_URL}/accounts/${pubkey}`);
  const j = await r.json();
  const native = (j.balances || []).find((b) => b.asset_type === "native");
  return native ? native.balance : null;
}

export const bigIntJson = (k, v) => (typeof v === "bigint" ? v.toString() : v);
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
