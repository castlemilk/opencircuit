module github.com/opencircuit/opencircuit/sdks/go

go 1.26.0

require (
	connectrpc.com/connect v1.18.1
	github.com/opencircuit/opencircuit/server v0.0.0
)

require google.golang.org/protobuf v1.36.5 // indirect

replace github.com/opencircuit/opencircuit/server => ../../server
