"""Bind the NOX offline contract to the pinned Rust KEE worker."""
from pathlib import Path

if __package__:
    from . import meta_optimizer
else:
    import meta_optimizer


class NativeEngines:
    """Load only the non-learning peers. The legacy NOX constructor imports Python KEE."""

    def __init__(self, campaign):
        self.learner = meta_optimizer
        self.learner.check_worker()
        here = Path(__file__).resolve()
        root = here.parents[2]
        peers = dict(
            source=root / "LLM-CLAW/tools/outcome_receipt.py",
            graph=root / "LLM-KG/tools/outcome_graph.py",
            grants=root / "LLM-MemShare/tools/decision_grant.py",
            lineage=root / "LLM-MemShare/tools/strategy_grants.py",
            runner=root / "LLM-Runner/tools/decision_pool.py",
            audit=here.with_name("search_audit.py"),
            gate=root / "PERFITRSI/tools/meta_gate.py",
        )
        source, manifest, lock = self.learner.SOURCES
        self.files = dict(
            **peers, kernel=campaign.HERE, shared=campaign.HERE.with_name("decision_batch.py"),
            pool=peers["runner"].with_name("repair_pool.py"),
            receipt=peers["source"].with_name("decision_receipt.py"),
            learner=source, learner_manifest=manifest, learner_lock=lock,
            transport=Path(self.learner.__file__), bindings=here,
        )
        self._pin = campaign.pin
        self.versions = {k: self._pin(path) for k, path in self.files.items()}
        for name, path in peers.items():
            setattr(self, name, campaign._load(path))

    def check(self):
        if self.learner is not meta_optimizer:
            raise ValueError("native KEE learner required")
        if any(self._pin(path) != self.versions[k] for k, path in self.files.items()):
            raise ValueError("implementation changed during review")
        self.learner.check_worker()
