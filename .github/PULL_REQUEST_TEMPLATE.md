<!-- What does this change, and why? -->

## Checklist

- [ ] Commits are signed off (`git commit -s`), certifying the
      [Developer Certificate of Origin](https://developercertificate.org/).
- [ ] New features, commands, queries and ports were made with the generators, and new modules
      were listed with `spellbook sync`, not by typing `mod` lines.
- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`,
      `spellbook check` and `spellbook sync --check` pass.
- [ ] Tests are at the service level, fast, deterministic and isolated; none touches the network
      or calls a model.
- [ ] `docs/architecture.md` is updated if the layout or a rule between layers changed.
