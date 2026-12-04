# oxidize-pdf-cli

MIT-licensed command-line adapter for the public `oxidize-pdf` Rust API. The
executable is named `oxidizePdf`.

Build and run from this repository:

```sh
cargo build --locked -p oxidize-pdf-cli
cargo run --locked -p oxidize-pdf-cli -- create --output hello.pdf --text "Hello, PDF"
cargo run --locked -p oxidize-pdf-cli -- demo --output demo.pdf
cargo run --locked -p oxidize-pdf-cli -- info hello.pdf
cargo run --locked -p oxidize-pdf-cli -- info hello.pdf --json
cargo run --locked -p oxidize-pdf-cli -- extract-text hello.pdf --pages 1
cargo run --locked -p oxidize-pdf-cli -- extract-text hello.pdf --output hello.txt
cargo run --locked -p oxidize-pdf-cli -- merge first.pdf second.pdf --output merged.pdf
cargo run --locked -p oxidize-pdf-cli -- split merged.pdf --output-dir pages
cargo run --locked -p oxidize-pdf-cli -- split merged.pdf --output-dir groups --group-size 2
cargo run --locked -p oxidize-pdf-cli -- rotate merged.pdf --output rotated.pdf --angle 90 --pages 1,3-5
```

Install the exact `oxidizePdf` executable from a checkout:

```sh
cargo install --locked --path oxidize-pdf-cli
```

Page numbers in `--pages` start at 1. Comma-separated pages and inclusive ranges
can be combined, for example `1,3-5`. Text extraction writes to stdout unless
`--output` is supplied. File-producing commands report an error if an output
already exists.
`merge` uses the first PDF as its preserved base and rejects source structures
that cannot be combined safely. `split` creates a new directory containing
`pages-0001-0001.pdf` style names; `--group-size` selects consecutive groups.
`rotate` accepts clockwise multiples of 90 degrees, including negative values.
The source PDFs are never modified. The CLI is a workspace member and is not
published to crates.io.
