#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token::{StellarAssetClient, TokenClient as SdkTokenClient},
    Address, Env, String, Vec,
};

const XLM: i128 = 10_000_000; // stroops per XLM
const REVIEW: u64 = 600; // 10-minute review window in tests

struct Fixture {
    env: Env,
    contract_id: Address,
    token_id: Address,
    client: Address,
    freelancer: Address,
    arbiter: Address,
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000_000);
    let issuer = Address::generate(&env);
    let client = Address::generate(&env);
    let freelancer = Address::generate(&env);
    let arbiter = Address::generate(&env);
    let token = env.register_stellar_asset_contract_v2(issuer);
    let token_id = token.address();
    StellarAssetClient::new(&env, &token_id).mint(&client, &(1_000 * XLM));
    let contract_id = env.register(OrbitEscrowContract, ());
    Fixture {
        env,
        contract_id,
        token_id,
        client,
        freelancer,
        arbiter,
    }
}

impl Fixture {
    fn client(&self) -> OrbitEscrowContractClient<'_> {
        OrbitEscrowContractClient::new(&self.env, &self.contract_id)
    }
    fn balance(&self, who: &Address) -> i128 {
        SdkTokenClient::new(&self.env, &self.token_id).balance(who)
    }
    /// Standard 3-milestone job: 5 + 3 + 2 XLM, deadline +1 day.
    fn make_job(&self, with_arbiter: bool) -> u32 {
        let titles = Vec::from_array(
            &self.env,
            [
                String::from_str(&self.env, "Design mockups"),
                String::from_str(&self.env, "Build API"),
                String::from_str(&self.env, "Launch + docs"),
            ],
        );
        let amounts = Vec::from_array(&self.env, [5 * XLM, 3 * XLM, 2 * XLM]);
        self.client().create_job(
            &self.client,
            &self.freelancer,
            &if with_arbiter {
                Some(self.arbiter.clone())
            } else {
                None
            },
            &self.token_id,
            &String::from_str(&self.env, "Landing page for a Jakarta coffee brand"),
            &titles,
            &amounts,
            &REVIEW,
            &(self.env.ledger().timestamp() + 86_400),
        )
    }
}

#[test]
fn happy_path_approve_pays_exact_milestone() {
    let f = setup();
    let c = f.client();
    let id = f.make_job(true);
    assert_eq!(id, 0);
    assert_eq!(c.job_count(), 1);
    assert_eq!(c.escrow_locked(&id), 0);

    c.fund(&id);
    assert_eq!(c.escrow_locked(&id), 10 * XLM);
    assert_eq!(f.balance(&f.client), 990 * XLM);

    // Double funding is rejected.
    assert!(matches!(c.try_fund(&id), Err(_) | Ok(Err(_))));

    c.submit_milestone(&id, &0, &String::from_str(&f.env, "https://example.com/mockups"));
    let m = c.get_milestone(&id, &0);
    assert_eq!(m.status, status::SUBMITTED);
    assert_eq!(c.claimable_at(&id, &0), 1_000_000 + REVIEW);

    let before = f.balance(&f.freelancer);
    c.approve(&id, &0);
    assert_eq!(f.balance(&f.freelancer) - before, 5 * XLM);
    assert_eq!(c.get_milestone(&id, &0).status, status::PAID);
    assert_eq!(c.escrow_locked(&id), 5 * XLM);
    assert_eq!(c.get_job(&id).paid_out, 5 * XLM);

    // Approving twice / approving a pending milestone fails.
    assert!(matches!(c.try_approve(&id, &0), Err(_) | Ok(Err(_))));
    assert!(matches!(c.try_approve(&id, &1), Err(_) | Ok(Err(_))));
}

#[test]
fn auto_release_after_silent_review_window() {
    let f = setup();
    let c = f.client();
    let id = f.make_job(false);
    c.fund(&id);
    c.submit_milestone(&id, &1, &String::from_str(&f.env, "api v1 shipped"));

    // Too early: the client still has time to review.
    f.env.ledger().set_timestamp(1_000_000 + REVIEW - 1);
    assert!(matches!(
        c.try_claim_after_review_window(&id, &1),
        Err(_) | Ok(Err(_))
    ));

    // Window passes with no approval and no dispute: freelancer claims.
    f.env.ledger().set_timestamp(1_000_000 + REVIEW);
    let before = f.balance(&f.freelancer);
    c.claim_after_review_window(&id, &1);
    assert_eq!(f.balance(&f.freelancer) - before, 3 * XLM);
    assert_eq!(c.get_milestone(&id, &1).status, status::PAID);
}

#[test]
fn refund_expired_returns_only_unsubmitted() {
    let f = setup();
    let c = f.client();
    let id = f.make_job(true);
    c.fund(&id);
    // Milestone 0 gets delivered; 1 and 2 never do.
    c.submit_milestone(&id, &0, &String::from_str(&f.env, "done"));

    // Before the deadline there is no refund.
    assert!(matches!(c.try_refund_expired(&id), Err(_) | Ok(Err(_))));

    // Past the deadline: pending 3 + 2 XLM come back, submitted 5 stays.
    f.env.ledger().set_timestamp(1_000_000 + 86_401);
    let before = f.balance(&f.client);
    let refunded = c.refund_expired(&id);
    assert_eq!(refunded, 5 * XLM);
    assert_eq!(f.balance(&f.client) - before, 5 * XLM);
    assert_eq!(c.get_milestone(&id, &0).status, status::SUBMITTED);
    assert_eq!(c.get_milestone(&id, &1).status, status::REFUNDED);
    assert_eq!(c.get_milestone(&id, &2).status, status::REFUNDED);
    assert_eq!(c.escrow_locked(&id), 5 * XLM);

    // Nothing left to refund a second time.
    assert!(matches!(c.try_refund_expired(&id), Err(_) | Ok(Err(_))));

    // The delivered milestone is still claimable after the deadline.
    let fb = f.balance(&f.freelancer);
    c.claim_after_review_window(&id, &0);
    assert_eq!(f.balance(&f.freelancer) - fb, 5 * XLM);
    assert_eq!(c.escrow_locked(&id), 0);

    // Late submissions are rejected.
    let id2 = f.make_job(false);
    c.fund(&id2);
    f.env
        .ledger()
        .set_timestamp(f.env.ledger().timestamp() + 86_401);
    assert!(matches!(
        c.try_submit_milestone(&id2, &0, &String::from_str(&f.env, "too late")),
        Err(_) | Ok(Err(_))
    ));
}

#[test]
fn dispute_split_by_arbiter() {
    let f = setup();
    let c = f.client();
    let id = f.make_job(true);
    c.fund(&id);
    c.submit_milestone(&id, &2, &String::from_str(&f.env, "launch done"));
    c.dispute(&id, &2, &f.client);
    assert_eq!(c.get_milestone(&id, &2).status, status::DISPUTED);

    // While disputed, neither approve nor auto-release can settle it.
    f.env.ledger().set_timestamp(1_000_000 + REVIEW + 1);
    assert!(matches!(c.try_approve(&id, &2), Err(_) | Ok(Err(_))));
    assert!(matches!(
        c.try_claim_after_review_window(&id, &2),
        Err(_) | Ok(Err(_))
    ));
    // Invalid split rejected.
    assert!(matches!(
        c.try_resolve_dispute(&id, &2, &10_001),
        Err(_) | Ok(Err(_))
    ));

    // 70% to the freelancer, 30% back to the client, on a 2 XLM milestone.
    let fb = f.balance(&f.freelancer);
    let cb = f.balance(&f.client);
    c.resolve_dispute(&id, &2, &7_000);
    assert_eq!(f.balance(&f.freelancer) - fb, 14 * XLM / 10);
    assert_eq!(f.balance(&f.client) - cb, 6 * XLM / 10);
    assert_eq!(c.get_milestone(&id, &2).status, status::RESOLVED);
    let job = c.get_job(&id);
    assert_eq!(job.paid_out, 14 * XLM / 10);
    assert_eq!(job.refunded, 6 * XLM / 10);
}

#[test]
fn validation_and_cancel_unfunded() {
    let f = setup();
    let c = f.client();
    let one_title = Vec::from_array(&f.env, [String::from_str(&f.env, "Only")]);
    let one_amount = Vec::from_array(&f.env, [XLM]);
    let deadline = 1_000_000 + 86_400;

    // Client == freelancer.
    assert!(matches!(
        c.try_create_job(
            &f.client,
            &f.client,
            &None,
            &f.token_id,
            &String::from_str(&f.env, "x"),
            &one_title,
            &one_amount,
            &REVIEW,
            &deadline
        ),
        Err(_) | Ok(Err(_))
    ));
    // Arbiter is one of the parties.
    assert!(matches!(
        c.try_create_job(
            &f.client,
            &f.freelancer,
            &Some(f.client.clone()),
            &f.token_id,
            &String::from_str(&f.env, "x"),
            &one_title,
            &one_amount,
            &REVIEW,
            &deadline
        ),
        Err(_) | Ok(Err(_))
    ));
    // Zero amount, title/amount mismatch, tiny review window, past deadline.
    let zero = Vec::from_array(&f.env, [0i128]);
    assert!(matches!(
        c.try_create_job(
            &f.client,
            &f.freelancer,
            &None,
            &f.token_id,
            &String::from_str(&f.env, "x"),
            &one_title,
            &zero,
            &REVIEW,
            &deadline
        ),
        Err(_) | Ok(Err(_))
    ));
    let two_amounts = Vec::from_array(&f.env, [XLM, XLM]);
    assert!(matches!(
        c.try_create_job(
            &f.client,
            &f.freelancer,
            &None,
            &f.token_id,
            &String::from_str(&f.env, "x"),
            &one_title,
            &two_amounts,
            &REVIEW,
            &deadline
        ),
        Err(_) | Ok(Err(_))
    ));
    assert!(matches!(
        c.try_create_job(
            &f.client,
            &f.freelancer,
            &None,
            &f.token_id,
            &String::from_str(&f.env, "x"),
            &one_title,
            &one_amount,
            &10,
            &deadline
        ),
        Err(_) | Ok(Err(_))
    ));
    assert!(matches!(
        c.try_create_job(
            &f.client,
            &f.freelancer,
            &None,
            &f.token_id,
            &String::from_str(&f.env, "x"),
            &one_title,
            &one_amount,
            &REVIEW,
            &999_999
        ),
        Err(_) | Ok(Err(_))
    ));

    // Unfunded job: no submissions, cancellable, then terminal.
    let id = f.make_job(false);
    assert!(matches!(
        c.try_submit_milestone(&id, &0, &String::from_str(&f.env, "early")),
        Err(_) | Ok(Err(_))
    ));
    // No arbiter on this job.
    c.fund(&id);
    c.submit_milestone(&id, &0, &String::from_str(&f.env, "work"));
    assert!(matches!(
        c.try_dispute(&id, &0, &f.client),
        Err(_) | Ok(Err(_))
    ));
    // Outsider cannot dispute (checked before arbiter existence on job 2).
    let id2 = f.make_job(true);
    c.fund(&id2);
    c.submit_milestone(&id2, &0, &String::from_str(&f.env, "work"));
    let outsider = Address::generate(&f.env);
    assert!(matches!(
        c.try_dispute(&id2, &0, &outsider),
        Err(_) | Ok(Err(_))
    ));

    let id3 = f.make_job(false);
    c.cancel_unfunded(&id3);
    assert!(c.get_job(&id3).cancelled);
    assert!(matches!(c.try_fund(&id3), Err(_) | Ok(Err(_))));
    assert!(matches!(c.try_cancel_unfunded(&id), Err(_) | Ok(Err(_)))); // funded
    assert_eq!(c.job_count(), 3);
}
