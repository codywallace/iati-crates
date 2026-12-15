"""Offline policy model. No GitHub, signing, identities or secrets.

Only trusted, independently collected facts belong here. The caller verifies
transport, authorship, scope of grants and reviews. Never consume PR artifacts
as attestations. Python 3.11+. See docs/assurance.md for the trust boundary.
"""
from dataclasses import asdict, dataclass
from hashlib import sha256
import json
import re

ACTIONS_BOT = 41898282
WATCH_PATH = "standards/upstream-watch.json"
CLA_SHA256 = "48e8f1ece0151859d73ab25357269f67d484528a1b7ac0835d472c0164a2dc33"
CHECKS = ("IATI independent CI", "IATI contributor rights", "IATI contribution review")


def digest(value):
    return sha256(json.dumps(value, sort_keys=True, separators=(",", ":"),
                             allow_nan=False).encode()).hexdigest()


def valid_id(value):
    return type(value) is int and value > 0


def hex_id(value, size=64):
    return isinstance(value, str) and bool(re.fullmatch(f"[a-f0-9]{{{size}}}", value))


@dataclass(frozen=True)
class Revision:
    repo: int
    pr: int
    base: str
    head: str
    tested: str
    event: str
    workflow: str
    policy: str
    # Complete reviewed changes and group composition, including each PR head.
    content: str
    group: str | None = None

    def valid(self):
        return (valid_id(self.repo) and valid_id(self.pr)
                and all(hex_id(x, 40) for x in (self.head, self.tested, self.base))
                and all(hex_id(x) for x in (self.workflow, self.policy, self.content))
                and ((self.event == "pull_request" and self.group is None)
                     or (self.event == "merge_group" and hex_id(self.group))))


def job_plan(trusted):
    """Expand only the reviewed workflow. Hash full steps, including uses, env and conditions."""
    result = {}
    for key, spec in trusted["jobs"].items():
        legs = spec["strategy"]["matrix"]["rust"] if key == "workspace" else [None]
        for leg in legs:
            name = spec["name"].replace("$" + "{{ matrix.rust }}", leg or "")
            steps = []
            for step in spec["steps"]:
                if "if" in step:
                    if step["if"] != "matrix.rust == 'stable'" or leg is None:
                        raise ValueError("unexpected mandatory step condition")
                    if leg != "stable":
                        continue
                steps.append([step["name"], digest(step), "success"])
            if name in result or not steps:
                raise ValueError("missing or ambiguous job")
            result[name] = steps
    return result


def verify_ci(revision, trusted_workflow, expected_run, received):
    """Compare complete independently normalized run evidence, including attempt and job steps."""
    if (not revision.valid() or not valid_id(expected_run[0]) or not valid_id(expected_run[1])
            or revision.workflow != digest(trusted_workflow)):
        return False
    plan = job_plan(trusted_workflow)
    jobs = [{"name": name, "conclusion": "success", "steps": plan[name]} for name in sorted(plan)]
    expected = dict(revision=asdict(revision), run=list(expected_run), source=15368, complete=True,
                    conclusion="success", jobs=jobs)
    return digest(received) == digest(expected)


@dataclass(frozen=True)
class Grant:
    account: int
    version: str
    agreement: str
    # Verified authority for this individual or an entity covering this exact contributor.
    start: int
    end: int
    scope: str
    entity: int | None = None
    authorized: bool = False
    # Verified signatures, UTC seconds. A missing signature never defaults to assent.
    contributor_signed: int | None = None
    owner_signed: int | None = None
    # A separately verified title determination for the owner's own rights.
    owner_title: bool = False
    # Active roster interval for an entity submission.
    roster: tuple[int, int] | None = None
    # Digests of expressly countersigned earlier-work schedules. The trusted
    # verifier checks both signatures, scope and effective time before projection.
    prior: tuple[str, ...] = ()
    disputed: bool = False


@dataclass(frozen=True)
class Patch:
    blob: str
    authors: tuple[int, ...]
    submitted: int
    coauthors: tuple[int, ...] = ()
    employer: int | None = None
    prior: bool = False
    external: bool = False
    generated: bool = False
    sponsor: int | None = None
    # References to independent, patch-specific provenance determinations.
    generator_clearance: str | None = None
    third_party_clearance: str | None = None
    path: str = ""
    original_revision: str = ""
    # Independently confirmed accounts for which the entity controls all rights
    # in this patch. Mixed rights require both grants by default.
    entity_controlled: tuple[int, ...] = ()


@dataclass(frozen=True)
class Evidence:
    proposer: int
    patches: tuple[Patch, ...]
    grants: tuple[Grant, ...]
    enumerated: int
    total: int
    # Multi-page traversal and verified range are separate from file counts.
    complete: bool = True
    identities_resolved: bool = True
    available: bool = True
    owner_approval: tuple[int, str] | None = None
    outside_review: tuple[int, str] | None = None
    current: bool = True
    resolved: bool = True
    # Independent attestation of the approved generator run, repository, ref,
    # workflow, baseline, canonical reconstruction and exclusive changed file.
    watch_run: str | None = None


def schedule_key(patch, account, entity, agreement, project):
    return digest([project, agreement, account, entity, asdict(patch)])


def covered(patch, account, entity, grants, agreement, project, owner):
    matches = [g for g in grants if g.account == account and g.entity == entity and g.scope == project]
    if len(matches) != 1:
        return False
    g = matches[0]
    if not (
        valid_id(account)
        and valid_id(g.account)
        and valid_id(patch.submitted)
        and (entity is None or valid_id(g.entity))
        and g.authorized is True
        and g.disputed is False
        and valid_id(g.start)
        and valid_id(g.end)
        and g.start < g.end
    ):
        return False
    if account == owner and entity is None:
        return g.owner_title is True and g.start <= patch.submitted < g.end
    if not (
        g.owner_title is False
        and (g.version, g.agreement) == agreement
        and g.version
        and hex_id(g.agreement)
        and valid_id(g.contributor_signed)
        and valid_id(g.owner_signed)
        and max(g.contributor_signed, g.owner_signed) == g.start
    ):
        return False
    if patch.prior:
        return bool(
            patch.path
            and hex_id(patch.original_revision, 40)
            and schedule_key(patch, account, entity, agreement, project) in g.prior
        )
    if entity is not None and not (
        g.roster
        and len(g.roster) == 2
        and all(map(valid_id, g.roster))
        and g.roster[0] <= patch.submitted < g.roster[1]
    ):
        return False
    return g.start <= patch.submitted < g.end


def evaluate(rev, evidence, owner, agreement, project):
    """Return separate rights and review decisions. No network or status publication."""
    e = evidence
    if not (rev.valid() and valid_id(owner) and valid_id(e.proposer) and project
            and e.available is True and e.complete is True and e.identities_resolved is True
            and e.current is True and e.resolved is True and valid_id(e.total)
            and valid_id(e.enumerated) and e.total == e.enumerated == len(e.patches)
            and rev.content == digest([asdict(p) for p in e.patches])):
        return False, False
    if e.proposer == ACTIONS_BOT:
        # A bot login or an editable marker is insufficient. No human patches,
        # copied material or additional paths qualify for this route.
        p = e.patches[0]
        if not (
            len(e.patches) == 1
            and e.watch_run == digest(asdict(rev))
            and p.path == WATCH_PATH
            and not p.authors
            and not p.coauthors
            and p.employer is None
            and p.generated is True
            and p.sponsor == owner
            and p.external is False
            and p.prior is False
            and valid_id(p.submitted)
        ):
            return False, False
    elif e.watch_run is not None:
        return False, False
    outside = False
    for patch in e.patches:
        if (
            type(patch.prior) is not bool
            or not hex_id(patch.blob)
            or type(patch.external) is not bool
            or type(patch.generated) is not bool
            or (patch.path == WATCH_PATH and e.proposer != ACTIONS_BOT)
            or (patch.employer is not None and not valid_id(patch.employer))
        ):
            return False, False
        people = patch.authors + patch.coauthors
        if patch.generated:
            if not valid_id(patch.sponsor) or patch.generator_clearance != patch.blob:
                return False, False
            people += (patch.sponsor,)
        elif not patch.authors or patch.sponsor is not None or patch.generator_clearance is not None:
            return False, False
        if patch.external and patch.third_party_clearance != patch.blob:
            return False, False
        if patch.entity_controlled and (
            patch.employer is None
            or any(not valid_id(account) or account not in people for account in patch.entity_controlled)
        ):
            return False, False
        if ACTIONS_BOT in people:
            return False, False
        outside |= patch.external or any(account != owner for account in people)
        for account in people:
            # Do not let an entity signature replace individual rights or vice versa.
            required = (None,) if patch.employer is None else (None, patch.employer)
            if account in patch.entity_controlled:
                required = (patch.employer,)
            for entity in required:
                if not covered(patch, account, entity, e.grants, agreement, project, owner):
                    return False, False
    if e.proposer != owner:
        return True, e.owner_approval == (owner, digest(asdict(rev)))
    if outside:
        review = e.outside_review
        return True, bool(review and valid_id(review[0]) and review[0] != owner
                          and all(review[0] not in p.authors + p.coauthors + (p.sponsor,) for p in e.patches)
                          and review[1] == digest(asdict(rev)))
    return True, True


def binding(revision, evidence):
    """Invalidate receipts even if only grants, review or dispute flags changed."""
    return digest([asdict(revision), asdict(evidence)])


def check_receipts(rev, evidence, sources, receipts):
    """Independent mandatory result sources. Never accept a display name alone."""
    if (not rev.valid() or set(sources) != set(CHECKS)
            or not all(valid_id(v) and v != 15368 for v in sources.values())):
        return False
    expected = [dict(context=k, app=sources[k], binding=binding(rev, evidence),
                     conclusion="success") for k in CHECKS]
    return digest(receipts) == digest(expected)


def eligible(revision, evidence, *, repository, policy, owner, agreement, project,
             workflow, run, observations, sources, receipts):
    """Combine independently collected inputs. A denial never posts a check or authorises a bypass."""
    try:
        return (valid_id(repository) and revision.repo == repository
                and revision.policy == policy
                and verify_ci(revision, workflow, run, observations)
                and all(evaluate(revision, evidence, owner, agreement, project))
                and check_receipts(revision, evidence, sources, receipts))
    except (AttributeError, IndexError, KeyError, TypeError, ValueError, RecursionError):
        # Missing, malformed or unencodable records require private investigation.
        return False
