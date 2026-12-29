#!/bin/sh
# Runs the tests of the Vulkan renderer with the validation layer of Khronos,
# and fails when the layer was not loaded or found an error.
set -eu
settings=$(mktemp)
log=$(mktemp)
cat > "$settings" <<'END'
khronos_validation.enables = VK_VALIDATION_FEATURE_ENABLE_SYNCHRONIZATION_VALIDATION_EXT
khronos_validation.debug_action = VK_DBG_LAYER_ACTION_LOG_MSG
khronos_validation.report_flags = error,warn
khronos_validation.log_filename = stdout
END
export VK_LAYER_SETTINGS_PATH="$settings"
export VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation
export VK_LOADER_DEBUG=layer
cargo test -p organza-linux --lib --locked -- --nocapture --test-threads=1 renderer::tests headless::tests > "$log" 2>&1 || {
    tail -n 100 "$log"
    exit 1
}
grep 'test result' "$log"
grep -q 'Insert instance layer.*VK_LAYER_KHRONOS_validation' "$log" || {
    echo 'The validation layer was not loaded:'
    grep -i layer "$log" | head -n 40
    exit 1
}
if grep -q 'VUID\|Validation Error\|SYNC-HAZARD' "$log"; then
    grep -A 6 'VUID\|Validation Error\|SYNC-HAZARD' "$log" | head -n 200
    exit 1
fi
