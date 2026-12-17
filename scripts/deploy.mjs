// Deploy OrbitEscrow to Stellar testnet.
// Writes scripts/deployment.json (contract ID + tx hashes, no secrets).
import fs from "node:fs";
import path from "node:path";
import { randomBytes } from "node:crypto";
import * as StellarSdk from "@stellar/stellar-sdk";
import { PROJECT_ROOT, getServer, getKeypair, submitTx, makeClient } from "./lib.mjs";

const WASM_PATH = path.join(
  PROJECT_ROOT,
  "target",
  "wasm32v1-none",
  "release",
  "orbit_escrow.wasm",
);

const server = getServer();
const deployer = getKeypair("orbit-client");
console.log("deployer:", deployer.publicKey());

const wasm = fs.readFileSync(WASM_PATH);
console.log("wasm bytes:", wasm.length);

// 1. Upload WASM
const uploadAccount = await server.getAccount(deployer.publicKey());
const uploadTx = new StellarSdk.TransactionBuilder(uploadAccount, {
  fee: "1000000",
  networkPassphrase: StellarSdk.Networks.TESTNET,
})
  .addOperation(StellarSdk.Operation.uploadContractWasm({ wasm }))
  .setTimeout(300)
  .build();
const { hash: uploadHash } = await submitTx(server, uploadTx, deployer, "upload WASM");
const wasmHash = StellarSdk.hash(wasm);
console.log("wasm hash:", Buffer.from(wasmHash).toString("hex"));

// 2. Create contract instance
const salt = randomBytes(32);
const createAccount = await server.getAccount(deployer.publicKey());
const createTx = new StellarSdk.TransactionBuilder(createAccount, {
  fee: "1000000",
  networkPassphrase: StellarSdk.Networks.TESTNET,
})
  .addOperation(
    StellarSdk.Operation.createCustomContract({
      wasmHash,
      address: StellarSdk.Address.fromString(deployer.publicKey()),
      salt,
    }),
  )
  .setTimeout(300)
  .build();
const { hash: createHash } = await submitTx(server, createTx, deployer, "create contract");

const networkId = StellarSdk.hash(Buffer.from(StellarSdk.Networks.TESTNET));
const preimage = StellarSdk.xdr.HashIdPreimage.envelopeTypeContractId(
  new StellarSdk.xdr.HashIdPreimageContractId({
    networkId,
    contractIdPreimage: StellarSdk.xdr.ContractIdPreimage.contractIdPreimageFromAddress(
      new StellarSdk.xdr.ContractIdPreimageFromAddress({
        address: StellarSdk.Address.fromString(deployer.publicKey()).toScAddress(),
        salt,
      }),
    ),
  }),
);
const contractId = StellarSdk.StrKey.encodeContract(StellarSdk.hash(preimage.toXDR()));
console.log("contract ID:", contractId);

// 3. Sanity read
const client = makeClient(server, contractId, deployer.publicKey());
console.log("job_count:", await client.simulate("job_count", []));

const out = {
  network: "testnet",
  contractId,
  wasmHash: Buffer.from(wasmHash).toString("hex"),
  uploadTxHash: uploadHash,
  createTxHash: createHash,
  deployer: deployer.publicKey(),
  explorer: `https://stellar.expert/explorer/testnet/contract/${contractId}`,
  deployedAt: new Date().toISOString(),
};
fs.writeFileSync(
  path.join(PROJECT_ROOT, "scripts", "deployment.json"),
  JSON.stringify(out, null, 2),
);
console.log("wrote scripts/deployment.json");
