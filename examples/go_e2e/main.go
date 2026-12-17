package main

import (
	"context"
	"fmt"
	"log"
	"os"

	opencircuit "github.com/opencircuit/opencircuit/sdks/go"
	v1 "github.com/opencircuit/opencircuit/server/gen/opencircuit/v1"
)

func main() {
	ctx := context.Background()
	client := opencircuit.NewClient("http://127.0.0.1:8080")

	// Build a real 12V LED driver using the fluent Go SDK
	circuit := opencircuit.NewCircuit("go-sdk-demo", "Go SDK Dual LED Bench").
		Board(88, 56, v1.SolderMaskColor_SOLDER_MASK_COLOR_EMERALD).
		AddVoltageSource("V1", 12.0, -32, 0).
		AddCapacitor("C1", 220e-6, -18, -12).
		AddResistor("R1", 270, 0, -10, v1.PackageFootprint_PACKAGE_FOOTPRINT_AXIAL_THT).
		AddLED("LED1", 2.1, 1.0, 0.58, 0.08, 22, -10).
		AddResistor("R2", 220, 0, 10, v1.PackageFootprint_PACKAGE_FOOTPRINT_SMD_1206).
		AddLED("LED2", 3.0, 0.08, 0.90, 1.0, 22, 10).
		Connect("VCC", "V1.+", "C1.+", "R1.1", "R2.1").
		Connect("A1", "R1.2", "LED1.A").
		Connect("A2", "R2.2", "LED2.A").
		Connect("GND", "V1.-", "C1.-", "LED1.K", "LED2.K").
		Build()

	created, err := client.CreateCircuit(ctx, circuit)
	if err != nil {
		log.Fatalf("CreateCircuit failed: %v", err)
	}
	fmt.Printf("[Go SDK] Created '%s' (id=%s, traces=%d, vias=%d)\n",
		created.Name, created.Id, len(created.Traces), len(created.Vias))

	res, err := client.RunSimulation(ctx, created.Id, nil, &v1.SimulationConfig{
		Mode:              v1.AnalysisMode_ANALYSIS_MODE_DC_OPERATING_POINT,
		IncludeParasitics: true,
		IncludeThermal:    true,
		AmbientTempC:      25.0,
	})
	if err != nil {
		log.Fatalf("RunSimulation failed: %v", err)
	}
	f := res.Frames[0]
	fmt.Printf("[Go SDK] DC Op: total_power=%.3fW peak_temp=%.1f°C LED1_lum=%.2f LED2_lum=%.2f\n",
		f.TotalPowerW, f.PeakTemperatureC,
		f.ComponentStates["LED1"].Luminance,
		f.ComponentStates["LED2"].Luminance)

	// Stream 10 transient frames via Connect-Go server-streaming!
	var streamed int
	err = client.StreamSimulation(ctx, created.Id, &v1.SimulationConfig{
		Mode:           v1.AnalysisMode_ANALYSIS_MODE_TRANSIENT,
		TimeStepS:      0.004,
		IncludeThermal: true,
	}, 10, func(idx uint32, fr *v1.SimulationFrame) error {
		streamed++
		return nil
	})
	if err != nil {
		log.Fatalf("StreamSimulation failed: %v", err)
	}
	fmt.Printf("[Go SDK] Streamed %d live transient telemetry frames\n", streamed)

	if os.Getenv("RENDER_OUT") != "" {
		png, err := client.RenderSnapshot(ctx, created.Id, v1.RenderMode_RENDER_MODE_STUDIO_PBR, 1024, 576)
		if err != nil {
			log.Fatalf("RenderSnapshot failed: %v", err)
		}
		if err := os.WriteFile(os.Getenv("RENDER_OUT"), png, 0o644); err != nil {
			log.Fatalf("write png: %v", err)
		}
		fmt.Printf("[Go SDK] Saved stylized 3D render (%d bytes) -> %s\n", len(png), os.Getenv("RENDER_OUT"))
	}
}
