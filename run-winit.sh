#!/bin/bash

# Simple script to run mattland-rust in winit mode with logging

LOG_FILE="/tmp/mattland-rust.log"

echo "Starting mattland-rust in winit mode..."
echo "Logs will be written to: $LOG_FILE"
echo ""

# Clear old log
> "$LOG_FILE"

# Run with logging
cargo run 2>&1 | tee "$LOG_FILE"

echo ""
echo "Compositor exited. Log saved to: $LOG_FILE"








