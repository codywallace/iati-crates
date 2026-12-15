"""Fictitious account numbers, test clocks and hashes only. No acceptance channel."""
from dataclasses import asdict, replace
import hashlib
import json
from pathlib import Path
import unittest

from assurance import (
    ACTIONS_BOT,
    CLA_SHA256,
    WATCH_PATH,
    schedule_key,
    CHECKS,
    Evidence,
    Grant,
    Patch,
    Revision,
    binding,
    check_receipts,
    digest,
    evaluate,
)

ROOT = Path(__file__).resolve().parents[1]
AGREEMENT = ("fiction", digest("fixture only"))
OWNER = 100


def grant(person, **kw):
    if person == OWNER:
        return replace(Grant(person, "", "", 1, 30, "demo", owner_title=True, authorized=True), **kw)
    return replace(
        Grant(
            person,
            *AGREEMENT,
            11,
            30,
            "demo",
            authorized=True,
            contributor_signed=9,
            owner_signed=11,
            roster=(11, 30) if kw.get("entity") else None,
        ),
        **kw,
    )


def revision(patches):
    return Revision(1, 2, "b"*40, "c"*40, "d"*40, "pull_request", "e"*64, "f"*64,
                    digest([asdict(p) for p in patches]))


P = Patch(digest("synthetic"), (101,), 20)
R = revision([P])
E = Evidence(101, (P,), (grant(101),), 1, 1, owner_approval=(OWNER, digest(asdict(R))))


def decide(rev=R, e=E):
    return evaluate(rev, e, OWNER, AGREEMENT, "demo")


class Assurance(unittest.TestCase):
    def test_active_terms_and_undeployed_checks(self):
        data = json.loads((ROOT / ".github/assurance.json").read_text())
        self.assertEqual(
            data,
            dict(
                state="undeployed",
                target="01-main",
                bypass_actors=[],
                approved_agreement=dict(
                    version="1.0",
                    sha256=CLA_SHA256,
                    beneficiary="Cody Wallace personally",
                    policy="required",
                ),
                checks=[dict(context=k, integration_id=None) for k in CHECKS],
            ),
        )
        self.assertEqual(
            hashlib.sha256((ROOT / "docs/legal/CLA.md").read_bytes()).hexdigest(),
            data["approved_agreement"]["sha256"],
        )
        self.assertTrue((ROOT / "CLAUDE.md").read_text().startswith("@AGENTS.md\n"))
        self.assertNotIn("@CLAUDE.md", (ROOT / "AGENTS.md").read_text())

    def test_paths(self):
        def case(label, expected, patch=P, grants=E.grants, proposer=101, review=None):
            rev = revision([patch])
            evidence = replace(E, patches=(patch,), grants=grants, proposer=proposer,
                               owner_approval=(OWNER, digest(asdict(rev))) if proposer != OWNER else None,
                               outside_review=(review, digest(asdict(rev))) if review else None)
            with self.subTest(label=label):
                self.assertEqual(all(decide(rev, evidence)), expected)

        case("individual", True)
        case("rename with same numeric identity", True, replace(P, authors=(101,)))
        case("reused handle", False, replace(P, authors=(103,)))
        case("unknown", False, replace(P, authors=(None,)))
        case("committer only", False, replace(P, authors=()))
        case("two authors", True, replace(P, authors=(101, 102)), (grant(101), grant(102)))
        co = replace(P, coauthors=(102,))
        case("missing coauthor", False, co)
        case("covered coauthor", True, co, (grant(101), grant(102)))
        case("ambiguous identity", False, grants=(grant(101), grant(101)))
        corp = replace(P, employer=201)
        auth = (grant(101), grant(101, entity=201))
        case("entity", True, corp, auth)
        case("missing individual", False, corp, auth[1:])
        case("missing employer", False, corp)
        entity_work = replace(corp, entity_controlled=(101,))
        case("all rights controlled by entity", True, entity_work, auth[1:])
        case("roster not enough", False, entity_work)
        case("unidentified employer", False, replace(P, entity_controlled=(101,)))
        case("someone else", False, replace(corp, entity_controlled=(102,)), auth)
        case("unsigned", False, corp, (grant(101), grant(101, entity=201, authorized=False)))
        case("employee absent", False, corp, (grant(101), grant(102, entity=201)))
        case("out of scope", False, corp, (grant(101), grant(101, scope="different", entity=201)))
        for time, expected in [(10, False), (11, True), (29, True), (30, False)]:
            case("employment period", expected, replace(corp, submitted=time), auth)
        bot = replace(P, authors=(), generated=True)
        case("bot alone", False, bot)
        case("no generator assurance", False, replace(bot, sponsor=101))
        case("sponsored generator", True, replace(bot, sponsor=101, generator_clearance=P.blob))
        case("external copy", False, replace(P, external=True))
        case("cleared import", True, replace(P, external=True, third_party_clearance=P.blob))
        prior = replace(P, prior=True, submitted=3, path="src/lib.rs", original_revision="3" * 40)
        case("unscheduled", False, prior)
        case("different earlier work", False, prior, (grant(101, prior=(digest("other"),)),))
        scheduled = (grant(101, prior=(schedule_key(prior, 101, None, AGREEMENT, "demo"),)),)
        case("scheduled", True, prior, scheduled)
        case("reused blob", False, replace(prior, path="other"), scheduled)
        case("wrong earlier revision", False, replace(prior, original_revision="4" * 40), scheduled)
        case("later signature", False, replace(P, submitted=10))
        case("missing owner signature", False, grants=(grant(101, owner_signed=None),))
        case("missing submitter signature", False, grants=(grant(101, contributor_signed=None),))
        case("second signer time", False, grants=(grant(101, contributor_signed=12),))
        case("roster revoked", False, corp, (grant(101), replace(auth[1], roster=(11, 20))))
        case("roster active before change", True, corp, (grant(101), replace(auth[1], roster=(11, 21))))
        case("stale roster", False, corp, (grant(101), replace(auth[1], roster=None)))
        case("forged owner title", False, grants=(grant(101, owner_title=True),))
        for key, value in (("version", "older"), ("agreement", digest("wrong")), ("disputed", True)):
            case(key, False, grants=(grant(101, **{key: value}),))
        own = replace(P, authors=(OWNER,))
        case("verified owner no reviewer", True, own, (grant(OWNER),), OWNER)
        case("owner missing authority", False, own, (), OWNER)
        mixed = replace(own, coauthors=(101,))
        grants = (grant(OWNER), grant(101))
        case("outside patch missing rights", False, mixed, grants[:1], OWNER, 104)
        case("review missing", False, mixed, grants, OWNER)
        case("self approval", False, mixed, grants, OWNER, OWNER)
        case("patch author reviewing own work", False, mixed, grants, OWNER, 101)
        case("outside independently reviewed", True, mixed, grants, OWNER, 104)
        case("owner submitted external material", False, replace(own, external=True,
             third_party_clearance=own.blob), (grant(OWNER),), OWNER)

    def test_watch_requires_standalone_source_and_review(self):
        p = replace(
            P, authors=(), generated=True, sponsor=OWNER, generator_clearance=P.blob, path=WATCH_PATH
        )

        def proposal(*patches):
            rev = revision(patches)
            pin = digest(asdict(rev))
            return rev, Evidence(
                ACTIONS_BOT,
                patches,
                (grant(OWNER),),
                len(patches),
                len(patches),
                owner_approval=(OWNER, pin),
                watch_run=pin,
            )

        rev, e = proposal(p)
        self.assertTrue(all(decide(rev, e)))
        for patch in (
            P,
            replace(p, authors=(101,)),
            replace(p, coauthors=(OWNER,)),
            replace(p, path="standards/sources.json"),
            replace(p, sponsor=101),
            replace(p, generator_clearance=None),
            replace(p, external=True),
        ):
            self.assertFalse(all(decide(*proposal(patch))))
        self.assertFalse(all(decide(*proposal(p, P))))
        self.assertFalse(all(decide(rev, replace(e, proposer=999, watch_run=None))))
        for bad in (
            dict(proposer=999),
            dict(watch_run=None),
            dict(grants=()),
            dict(owner_approval=None),
            dict(owner_approval=(OWNER, digest("stale"))),
        ):
            self.assertFalse(all(decide(rev, replace(e, **bad))))
        self.assertFalse(all(decide(replace(rev, head="2" * 40), e)))

    def test_revision_and_outage(self):
        for key, value in [("current", False), ("complete", False), ("available", False),
                           ("identities_resolved", False), ("resolved", False), ("total", 2),
                           ("enumerated", 0), ("owner_approval", None),
                           ("owner_approval", (101, digest(asdict(R))))]:
            with self.subTest(field=key):
                self.assertFalse(all(decide(R, replace(E, **{key: value}))))
        changed = replace(R, head="1"*40)
        self.assertEqual(decide(changed), (True, False))
        self.assertTrue(all(decide(changed, replace(E, owner_approval=(OWNER, digest(asdict(changed)))))))
        self.assertFalse(all(decide(e=replace(E, patches=(replace(P, blob=digest("new")),)))))
        self.assertFalse(all(decide(replace(R, event="merge_group"))))

    def test_receipt_source_freshness_and_scope(self):
        sources = dict.fromkeys(CHECKS, 321)
        receipts = [dict(context=k, app=321, binding=binding(R, E), conclusion="success") for k in CHECKS]
        self.assertTrue(check_receipts(R, E, sources, receipts))
        self.assertFalse(check_receipts(R, replace(E, grants=()), sources, receipts))
        for key, value in (("repo", 2), ("pr", 8), ("base", "8"*40), ("tested", "0"*40),
                           ("workflow", "1"*64), ("policy", "2"*64), ("head", "3"*40)):
            self.assertFalse(check_receipts(replace(R, **{key: value}), E, sources, receipts))
        for mutation in (dict(app=999), dict(conclusion="neutral"), dict(conclusion="skipped")):
            self.assertFalse(check_receipts(R, E, sources, [receipts[0] | mutation, *receipts[1:]]))
        self.assertFalse(check_receipts(R, E, sources, receipts[:-1]))
        self.assertFalse(check_receipts(R, E, sources, receipts + receipts[:1]))


if __name__ == "__main__":
    unittest.main()
