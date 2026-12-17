//! OrbitEscrow — milestone escrow for cross-border freelance work.
//!
//! The problem this solves is the oldest one in remote freelancing: the
//! client does not want to pay before the work exists, and the freelancer
//! does not want to work before the money exists. OrbitEscrow removes the
//! standoff. The client locks the full job budget in a Soroban contract,
//! split into milestones. Each milestone is released only when one of three
//! things happens:
//!
//! 1. the client approves the submitted milestone (`approve`), or
//! 2. the client stays silent past the review window and the freelancer
//!    claims it (`claim_after_review_window`) — ghosting cannot trap funds, or
//! 3. an optional arbiter splits a disputed milestone (`resolve_dispute`).
//!
//! If the job deadline passes with milestones never submitted, the client
//! reclaims exactly those unsubmitted amounts (`refund_expired`). Submitted
//! or disputed milestones are never refundable, so a client cannot take the
//! work and the money too.
//!
//! All amounts are in the token's smallest unit (stroops for native XLM via
//! its Stellar Asset Contract). One contract instance hosts many jobs.

#![no_std]
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token::TokenClient,
    Address, Env, String, Vec,
};

/// Maximum milestones per job (keeps storage and fees predictable).
pub const MAX_MILESTONES: u32 = 10;
/// Minimum review window: long enough to be a real review, short enough to
/// demo. Production jobs would use days.
pub const MIN_REVIEW_WINDOW_SECS: u64 = 30;
/// Persistent-storage TTL target, roughly 30 days of ledgers.
const TTL_EXTEND_TO: u32 = 518_400;
const TTL_THRESHOLD: u32 = 100_000;

/// Milestone lifecycle states, stored as `u32` for a stable wire format.
pub mod status {
    pub const PENDING: u32 = 0;
    pub const SUBMITTED: u32 = 1;
    pub const PAID: u32 = 2;
    pub const DISPUTED: u32 = 3;
    pub const REFUNDED: u32 = 4;
    /// Settled by an arbiter split (freelancer and/or client received funds).
    pub const RESOLVED: u32 = 5;
}

/// How a milestone payout was triggered (`MilestonePaid.via`).
pub mod via {
    pub const APPROVED: u32 = 0;
    pub const AUTO_RELEASE: u32 = 1;
    pub const ARBITER: u32 = 2;
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Job {
    pub client: Address,
    pub freelancer: Address,
    /// Optional neutral third party who can split a disputed milestone.
    pub arbiter: Option<Address>,
    /// Token held in escrow (e.g. native XLM Stellar Asset Contract).
    pub token: Address,
    pub title: String,
    /// Sum of all milestone amounts.
    pub total: i128,
    /// True once the client has locked `total` in the contract.
    pub funded: bool,
    /// True if the client cancelled before funding. Terminal.
    pub cancelled: bool,
    /// Seconds the client has to review a submission before auto-release.
    pub review_window_secs: u64,
    /// Ledger timestamp after which unsubmitted milestones are refundable
    /// and new submissions are rejected.
    pub deadline: u64,
    pub created_at: u64,
    /// Cumulative amount paid to the freelancer (approvals, auto-releases,
    /// and the freelancer's share of arbiter splits).
    pub paid_out: i128,
    /// Cumulative amount returned to the client (expiry refunds and the
    /// client's share of arbiter splits).
    pub refunded: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Milestone {
    pub title: String,
    pub amount: i128,
    /// One of `status::*`.
    pub status: u32,
    /// Ledger timestamp of submission, 0 while pending.
    pub submitted_at: u64,
    /// Freelancer's submission note (link / hash of the deliverable).
    pub note: String,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    NextJobId,
    Job(u32),
    Milestones(u32),
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    JobNotFound = 1,
    MilestoneNotFound = 2,
    InvalidParties = 3,
    InvalidMilestones = 4,
    InvalidAmount = 5,
    InvalidReviewWindow = 6,
    InvalidDeadline = 7,
    NotFunded = 8,
    AlreadyFunded = 9,
    JobCancelled = 10,
    WrongStatus = 11,
    ReviewWindowOpen = 12,
    DeadlinePassed = 13,
    DeadlineNotReached = 14,
    NothingToRefund = 15,
    NoArbiter = 16,
    NotAParty = 17,
    InvalidSplit = 18,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JobCreated {
    #[topic]
    pub job_id: u32,
    pub client: Address,
    pub freelancer: Address,
    pub total: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JobFunded {
    #[topic]
    pub job_id: u32,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MilestoneSubmitted {
    #[topic]
    pub job_id: u32,
    pub milestone: u32,
    pub submitted_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MilestonePaid {
    #[topic]
    pub job_id: u32,
    pub milestone: u32,
    pub freelancer: Address,
    pub amount: i128,
    /// One of `via::*`.
    pub via: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MilestoneDisputed {
    #[topic]
    pub job_id: u32,
    pub milestone: u32,
    pub raised_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeResolved {
    #[topic]
    pub job_id: u32,
    pub milestone: u32,
    pub freelancer_amount: i128,
    pub client_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpiredRefunded {
    #[topic]
    pub job_id: u32,
    pub client: Address,
    pub amount: i128,
    pub milestones_refunded: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JobCancelled {
    #[topic]
    pub job_id: u32,
    pub client: Address,
}

#[contract]
pub struct OrbitEscrowContract;

#[contractimpl]
impl OrbitEscrowContract {
    /// Create a job with 1..=10 milestones. Returns the job id.
    /// The job starts unfunded; call `fund` to lock the budget.
    #[allow(clippy::too_many_arguments)]
    pub fn create_job(
        env: Env,
        client: Address,
        freelancer: Address,
        arbiter: Option<Address>,
        token: Address,
        title: String,
        milestone_titles: Vec<String>,
        milestone_amounts: Vec<i128>,
        review_window_secs: u64,
        deadline: u64,
    ) -> Result<u32, Error> {
        client.require_auth();
        if client == freelancer {
            return Err(Error::InvalidParties);
        }
        if let Some(a) = &arbiter {
            if *a == client || *a == freelancer {
                return Err(Error::InvalidParties);
            }
        }
        let n = milestone_amounts.len();
        if n == 0 || n > MAX_MILESTONES || milestone_titles.len() != n {
            return Err(Error::InvalidMilestones);
        }
        let mut total: i128 = 0;
        for amount in milestone_amounts.iter() {
            if amount <= 0 {
                return Err(Error::InvalidAmount);
            }
            total += amount;
        }
        if review_window_secs < MIN_REVIEW_WINDOW_SECS {
            return Err(Error::InvalidReviewWindow);
        }
        let now = env.ledger().timestamp();
        if deadline <= now {
            return Err(Error::InvalidDeadline);
        }

        let id: u32 = env
            .storage()
            .persistent()
            .get(&DataKey::NextJobId)
            .unwrap_or(0);
        let job = Job {
            client: client.clone(),
            freelancer: freelancer.clone(),
            arbiter,
            token,
            title,
            total,
            funded: false,
            cancelled: false,
            review_window_secs,
            deadline,
            created_at: now,
            paid_out: 0,
            refunded: 0,
        };
        let mut milestones = Vec::new(&env);
        for i in 0..n {
            milestones.push_back(Milestone {
                title: milestone_titles.get(i).unwrap(),
                amount: milestone_amounts.get(i).unwrap(),
                status: status::PENDING,
                submitted_at: 0,
                note: String::from_str(&env, ""),
            });
        }
        Self::save_job(&env, id, &job);
        Self::save_milestones(&env, id, &milestones);
        env.storage()
            .persistent()
            .set(&DataKey::NextJobId, &(id + 1));
        JobCreated {
            job_id: id,
            client,
            freelancer,
            total,
        }
        .publish(&env);
        Ok(id)
    }

    /// Lock the full job budget in escrow. Client only, once.
    pub fn fund(env: Env, job_id: u32) -> Result<(), Error> {
        let mut job = Self::load_job(&env, job_id)?;
        job.client.require_auth();
        if job.cancelled {
            return Err(Error::JobCancelled);
        }
        if job.funded {
            return Err(Error::AlreadyFunded);
        }
        TokenClient::new(&env, &job.token).transfer(
            &job.client,
            &env.current_contract_address(),
            &job.total,
        );
        job.funded = true;
        Self::save_job(&env, job_id, &job);
        JobFunded {
            job_id,
            amount: job.total,
        }
        .publish(&env);
        Ok(())
    }

    /// Cancel a job that was never funded. Client only. No funds move.
    pub fn cancel_unfunded(env: Env, job_id: u32) -> Result<(), Error> {
        let mut job = Self::load_job(&env, job_id)?;
        job.client.require_auth();
        if job.cancelled {
            return Err(Error::JobCancelled);
        }
        if job.funded {
            return Err(Error::AlreadyFunded);
        }
        job.cancelled = true;
        Self::save_job(&env, job_id, &job);
        JobCancelled {
            job_id,
            client: job.client.clone(),
        }
        .publish(&env);
        Ok(())
    }

    /// Freelancer marks a milestone delivered, with a note pointing at the
    /// deliverable (URL or content hash). Starts the review window.
    pub fn submit_milestone(
        env: Env,
        job_id: u32,
        milestone: u32,
        note: String,
    ) -> Result<(), Error> {
        let job = Self::load_live_funded_job(&env, job_id)?;
        job.freelancer.require_auth();
        if env.ledger().timestamp() > job.deadline {
            return Err(Error::DeadlinePassed);
        }
        let mut milestones = Self::load_milestones(&env, job_id);
        let mut m = Self::milestone_at(&milestones, milestone)?;
        if m.status != status::PENDING {
            return Err(Error::WrongStatus);
        }
        m.status = status::SUBMITTED;
        m.submitted_at = env.ledger().timestamp();
        m.note = note;
        milestones.set(milestone, m.clone());
        Self::save_milestones(&env, job_id, &milestones);
        MilestoneSubmitted {
            job_id,
            milestone,
            submitted_at: m.submitted_at,
        }
        .publish(&env);
        Ok(())
    }

    /// Client approves a submitted milestone: it pays out immediately.
    pub fn approve(env: Env, job_id: u32, milestone: u32) -> Result<(), Error> {
        let mut job = Self::load_live_funded_job(&env, job_id)?;
        job.client.require_auth();
        let mut milestones = Self::load_milestones(&env, job_id);
        let mut m = Self::milestone_at(&milestones, milestone)?;
        if m.status != status::SUBMITTED {
            return Err(Error::WrongStatus);
        }
        m.status = status::PAID;
        milestones.set(milestone, m.clone());
        TokenClient::new(&env, &job.token).transfer(
            &env.current_contract_address(),
            &job.freelancer,
            &m.amount,
        );
        job.paid_out += m.amount;
        Self::save_milestones(&env, job_id, &milestones);
        Self::save_job(&env, job_id, &job);
        MilestonePaid {
            job_id,
            milestone,
            freelancer: job.freelancer.clone(),
            amount: m.amount,
            via: via::APPROVED,
        }
        .publish(&env);
        Ok(())
    }

    /// Auto-release: if the client neither approved nor disputed within the
    /// review window, the freelancer claims the milestone. Silence pays.
    pub fn claim_after_review_window(
        env: Env,
        job_id: u32,
        milestone: u32,
    ) -> Result<(), Error> {
        let mut job = Self::load_live_funded_job(&env, job_id)?;
        job.freelancer.require_auth();
        let mut milestones = Self::load_milestones(&env, job_id);
        let mut m = Self::milestone_at(&milestones, milestone)?;
        if m.status != status::SUBMITTED {
            return Err(Error::WrongStatus);
        }
        let unlock_at = m.submitted_at + job.review_window_secs;
        if env.ledger().timestamp() < unlock_at {
            return Err(Error::ReviewWindowOpen);
        }
        m.status = status::PAID;
        milestones.set(milestone, m.clone());
        TokenClient::new(&env, &job.token).transfer(
            &env.current_contract_address(),
            &job.freelancer,
            &m.amount,
        );
        job.paid_out += m.amount;
        Self::save_milestones(&env, job_id, &milestones);
        Self::save_job(&env, job_id, &job);
        MilestonePaid {
            job_id,
            milestone,
            freelancer: job.freelancer.clone(),
            amount: m.amount,
            via: via::AUTO_RELEASE,
        }
        .publish(&env);
        Ok(())
    }

    /// Either party escalates a submitted milestone to the arbiter.
    /// A disputed milestone can no longer be approved, claimed, or refunded;
    /// only `resolve_dispute` settles it.
    pub fn dispute(env: Env, job_id: u32, milestone: u32, caller: Address) -> Result<(), Error> {
        let job = Self::load_live_funded_job(&env, job_id)?;
        caller.require_auth();
        if caller != job.client && caller != job.freelancer {
            return Err(Error::NotAParty);
        }
        if job.arbiter.is_none() {
            return Err(Error::NoArbiter);
        }
        let mut milestones = Self::load_milestones(&env, job_id);
        let mut m = Self::milestone_at(&milestones, milestone)?;
        if m.status != status::SUBMITTED {
            return Err(Error::WrongStatus);
        }
        m.status = status::DISPUTED;
        milestones.set(milestone, m);
        Self::save_milestones(&env, job_id, &milestones);
        MilestoneDisputed {
            job_id,
            milestone,
            raised_by: caller,
        }
        .publish(&env);
        Ok(())
    }

    /// Arbiter settles a dispute by splitting the milestone:
    /// `freelancer_bps` basis points (0..=10_000) go to the freelancer,
    /// the remainder returns to the client.
    pub fn resolve_dispute(
        env: Env,
        job_id: u32,
        milestone: u32,
        freelancer_bps: u32,
    ) -> Result<(), Error> {
        let mut job = Self::load_live_funded_job(&env, job_id)?;
        let arbiter = job.arbiter.clone().ok_or(Error::NoArbiter)?;
        arbiter.require_auth();
        if freelancer_bps > 10_000 {
            return Err(Error::InvalidSplit);
        }
        let mut milestones = Self::load_milestones(&env, job_id);
        let mut m = Self::milestone_at(&milestones, milestone)?;
        if m.status != status::DISPUTED {
            return Err(Error::WrongStatus);
        }
        let freelancer_amount = m.amount * (freelancer_bps as i128) / 10_000;
        let client_amount = m.amount - freelancer_amount;
        m.status = status::RESOLVED;
        milestones.set(milestone, m.clone());
        let token = TokenClient::new(&env, &job.token);
        if freelancer_amount > 0 {
            token.transfer(
                &env.current_contract_address(),
                &job.freelancer,
                &freelancer_amount,
            );
        }
        if client_amount > 0 {
            token.transfer(&env.current_contract_address(), &job.client, &client_amount);
        }
        job.paid_out += freelancer_amount;
        job.refunded += client_amount;
        Self::save_milestones(&env, job_id, &milestones);
        Self::save_job(&env, job_id, &job);
        DisputeResolved {
            job_id,
            milestone,
            freelancer_amount,
            client_amount,
        }
        .publish(&env);
        Ok(())
    }

    /// After the job deadline, the client reclaims every milestone that was
    /// never submitted. Submitted/disputed milestones stay locked for the
    /// freelancer/arbiter path — delivered work cannot be clawed back.
    /// Returns the refunded amount.
    pub fn refund_expired(env: Env, job_id: u32) -> Result<i128, Error> {
        let mut job = Self::load_live_funded_job(&env, job_id)?;
        job.client.require_auth();
        if env.ledger().timestamp() <= job.deadline {
            return Err(Error::DeadlineNotReached);
        }
        let mut milestones = Self::load_milestones(&env, job_id);
        let mut refund: i128 = 0;
        let mut count: u32 = 0;
        for i in 0..milestones.len() {
            let mut m = milestones.get(i).unwrap();
            if m.status == status::PENDING {
                m.status = status::REFUNDED;
                refund += m.amount;
                count += 1;
                milestones.set(i, m);
            }
        }
        if refund == 0 {
            return Err(Error::NothingToRefund);
        }
        TokenClient::new(&env, &job.token).transfer(
            &env.current_contract_address(),
            &job.client,
            &refund,
        );
        job.refunded += refund;
        Self::save_milestones(&env, job_id, &milestones);
        Self::save_job(&env, job_id, &job);
        ExpiredRefunded {
            job_id,
            client: job.client.clone(),
            amount: refund,
            milestones_refunded: count,
        }
        .publish(&env);
        Ok(refund)
    }

    // ---- Views (no auth) ----

    pub fn get_job(env: Env, job_id: u32) -> Result<Job, Error> {
        Self::load_job(&env, job_id)
    }

    pub fn get_milestones(env: Env, job_id: u32) -> Result<Vec<Milestone>, Error> {
        Self::load_job(&env, job_id)?;
        Ok(Self::load_milestones(&env, job_id))
    }

    pub fn get_milestone(env: Env, job_id: u32, milestone: u32) -> Result<Milestone, Error> {
        Self::load_job(&env, job_id)?;
        Self::milestone_at(&Self::load_milestones(&env, job_id), milestone)
    }

    pub fn job_count(env: Env) -> u32 {
        env.storage()
            .persistent()
            .get(&DataKey::NextJobId)
            .unwrap_or(0)
    }

    /// Amount still locked for this job: total - paid_out - refunded
    /// (0 before funding, since nothing is locked yet).
    pub fn escrow_locked(env: Env, job_id: u32) -> Result<i128, Error> {
        let job = Self::load_job(&env, job_id)?;
        if !job.funded {
            return Ok(0);
        }
        Ok(job.total - job.paid_out - job.refunded)
    }

    /// When a submitted milestone becomes claimable via auto-release.
    pub fn claimable_at(env: Env, job_id: u32, milestone: u32) -> Result<u64, Error> {
        let job = Self::load_job(&env, job_id)?;
        let m = Self::milestone_at(&Self::load_milestones(&env, job_id), milestone)?;
        if m.status != status::SUBMITTED {
            return Err(Error::WrongStatus);
        }
        Ok(m.submitted_at + job.review_window_secs)
    }

    // ---- Internals ----

    fn load_job(env: &Env, job_id: u32) -> Result<Job, Error> {
        env.storage()
            .persistent()
            .get(&DataKey::Job(job_id))
            .ok_or(Error::JobNotFound)
    }

    fn load_live_funded_job(env: &Env, job_id: u32) -> Result<Job, Error> {
        let job = Self::load_job(env, job_id)?;
        if job.cancelled {
            return Err(Error::JobCancelled);
        }
        if !job.funded {
            return Err(Error::NotFunded);
        }
        Ok(job)
    }

    fn load_milestones(env: &Env, job_id: u32) -> Vec<Milestone> {
        env.storage()
            .persistent()
            .get(&DataKey::Milestones(job_id))
            .unwrap_or(Vec::new(env))
    }

    fn milestone_at(milestones: &Vec<Milestone>, idx: u32) -> Result<Milestone, Error> {
        milestones.get(idx).ok_or(Error::MilestoneNotFound)
    }

    fn save_job(env: &Env, job_id: u32, job: &Job) {
        let key = DataKey::Job(job_id);
        env.storage().persistent().set(&key, job);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn save_milestones(env: &Env, job_id: u32, milestones: &Vec<Milestone>) {
        let key = DataKey::Milestones(job_id);
        env.storage().persistent().set(&key, milestones);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }
}

mod test;
