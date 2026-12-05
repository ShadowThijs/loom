build:
	cargo build --release
	cp ./target/release/loom .

b: build
