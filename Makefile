.PHONY: all proto build test run-engine run-server run-desktop render-showcase clean

all: proto build test

proto:
	cd proto && buf lint && buf generate && buf generate --template buf.gen.ts.yaml
	protoc -I proto --python_out=sdks/python proto/opencircuit/v1/*.proto
	touch sdks/python/opencircuit/v1/__init__.py

build:
	cd crates && cargo build --workspace
	cd server && go build -o bin/opencircuit-server ./cmd/opencircuit-server
	cd sdks/typescript && pnpm run build

test:
	cd crates && cargo test --workspace
	cd sdks/go && go test -v ./...
	cd sdks/typescript && pnpm run build && pnpm test
	cd sdks/python && .venv/bin/pytest -v

run-engine:
	cd crates && cargo run --release -p opencircuit-engine -- serve --addr 127.0.0.1:50051

run-server:
	cd server && ./bin/opencircuit-server -addr 127.0.0.1:8080 -engine http://127.0.0.1:50051

run-desktop:
	cd crates && cargo run --release -p opencircuit-desktop

render-showcase:
	mkdir -p renders
	cd crates && cargo run -p opencircuit-engine -- render mosfet_led_driver --mode studio --out ../renders/mosfet_studio.png
	cd crates && cargo run -p opencircuit-engine -- render thermal_stress_array --mode thermal --out ../renders/thermal_vision.png
	cd crates && cargo run -p opencircuit-engine -- render rlc_opamp_filter --mode xray --out ../renders/rlc_xray.png
	cd crates && cargo run -p opencircuit-engine -- render cmos_logic_clock --mode blueprint --out ../renders/cmos_blueprint.png

clean:
	rm -rf crates/target server/bin sdks/typescript/dist renders
