# Contributing

Start with a small synthetic reproduction. Tell us what you expected to
see, what was observed and which files were actually read. For changes to
the meaning of a verdict, write a decision record and a regression first.

Use stable Rust, Python 3.9 or newer and Git. Run from the checkout root.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python scripts/check_docs.py
```

Keep changes focused. Update both READMEs for changes to examples, record
limitations and include a test command in the pull request. Separate changes
to benchmarks from changes to the implementation under test. Always distinguish
a synthetic comparison from measurements of a real agent.

Please follow the [code of conduct](CODE_OF_CONDUCT.md) and
[security reporting instructions](SECURITY.md). Contributions are accepted
under the [MIT license](LICENSE).
