#!/usr/bin/env bash
# ClearExit — reproducible Stellar Testnet deployment + 4 live scenarios.
#
# Usage:
#   ./scripts/deploy_testnet.sh
#
# Requires: stellar CLI 30.x, curl, python3.
# Signing keys are created in the local Stellar identity store
# (~/.config/stellar/identity) and are NEVER written into the repository.
# The script deploys NEW contract instances and rewrites deployment/testnet.json
# with public addresses, contract IDs, WASM hashes and transaction hashes only.
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

NETWORK=testnet
LOG_DIR="$ROOT/deployment/logs"
mkdir -p "$LOG_DIR" deployment

WASM_DIR="$ROOT/target/wasm32v1-none/release"
if [[ ! -f "$WASM_DIR/clearexit_vault.wasm" ]]; then
  echo "Building WASMs (wasm32v1-none)..."
  stellar contract build
fi

IDENTITIES=(clearexit-admin clearexit-updater clearexit-lp1 clearexit-lp2 clearexit-holder clearexit-demo)
for n in "${IDENTITIES[@]}"; do
  if ! stellar keys public-key "$n" >/dev/null 2>&1; then
    echo "Generating and funding $n"
    stellar keys generate "$n" --network "$NETWORK" --fund >/dev/null
  else
    addr="$(stellar keys public-key "$n")"
    if ! curl -sf "https://horizon-testnet.stellar.org/accounts/$addr" >/dev/null; then
      echo "Funding existing identity $n"
      curl -sf "https://friendbot.stellar.org/?addr=$addr" >/dev/null
    fi
  fi
done

ADMIN=clearexit-admin
UPDATER_ADDR="$(stellar keys public-key clearexit-updater)"

tx_hash() {
  grep -o 'Signing transaction: [0-9a-f]\{64\}' "$1" | tail -1 | awk '{print $3}'
}

invoke() {
  local label="$1"; shift
  stellar contract invoke --network "$NETWORK" "$@" >"$LOG_DIR/$label.log" 2>&1
  echo "  $label  $(tx_hash "$LOG_DIR/$label.log")"
}

deploy_wasm() {
  local alias="$1" wasm="$2"
  stellar contract deploy --wasm "$wasm" --source-account "$ADMIN" --network "$NETWORK" --alias "$alias" \
    >"$LOG_DIR/deploy_$alias.log" 2>&1
  tail -1 "$LOG_DIR/deploy_$alias.log"
}

deploy_hash() {
  local alias="$1" hash="$2"
  stellar contract deploy --wasm-hash "$hash" --source-account "$ADMIN" --network "$NETWORK" --alias "$alias" \
    >"$LOG_DIR/deploy_$alias.log" 2>&1
  tail -1 "$LOG_DIR/deploy_$alias.log"
}

echo "== Deploy contracts"
FEED_A="$(deploy_wasm feed_a "$WASM_DIR/clearexit_price_feed.wasm")"
PF_HASH="$(sha256sum "$WASM_DIR/clearexit_price_feed.wasm" | awk '{print $1}')"
FEED_B="$(deploy_hash feed_b "$PF_HASH")"
FEED_C="$(deploy_hash feed_c "$PF_HASH")"
TBILL="$(deploy_wasm tTBILL "$WASM_DIR/clearexit_regulated_token.wasm")"
RT_HASH="$(sha256sum "$WASM_DIR/clearexit_regulated_token.wasm" | awk '{print $1}')"
TUSDC="$(deploy_hash tUSDC "$RT_HASH")"
GUARD="$(deploy_wasm oracle_guard "$WASM_DIR/clearexit_oracle_guard.wasm")"
VAULT="$(deploy_wasm clearexit_vault "$WASM_DIR/clearexit_vault.wasm")"

echo "feed_a $FEED_A"
echo "feed_b $FEED_B"
echo "feed_c $FEED_C"
echo "tTBILL $TBILL"
echo "tUSDC $TUSDC"
echo "oracle_guard $GUARD"
echo "clearexit_vault $VAULT"

echo "== Initialize"
invoke init_feed_a --id "$FEED_A" --source-account "$ADMIN" -- initialize --admin "$ADMIN" --updater "$UPDATER_ADDR" --decimals 7 --base_asset '{"Other":"USD"}'
invoke init_feed_b --id "$FEED_B" --source-account "$ADMIN" -- initialize --admin "$ADMIN" --updater "$UPDATER_ADDR" --decimals 8 --base_asset '{"Other":"USD"}'
invoke init_feed_c --id "$FEED_C" --source-account "$ADMIN" -- initialize --admin "$ADMIN" --updater "$UPDATER_ADDR" --decimals 14 --base_asset '{"Other":"USD"}'
invoke init_tTBILL --id "$TBILL" --source-account "$ADMIN" -- initialize --admin "$ADMIN" --decimals 7 --name '"ClearExit Test T-Bill"' --symbol '"tTBILL"' --allowlist_required --clawback_enabled --faucet_cap 1000000000000
invoke init_tUSDC --id "$TUSDC" --source-account "$ADMIN" -- initialize --admin "$ADMIN" --decimals 7 --name '"ClearExit Test USDC"' --symbol '"tUSDC"' --faucet_cap 1000000000000

TS="$(date +%s)"
invoke price_feed_a --id "$FEED_A" --source-account clearexit-updater -- set_price --caller clearexit-updater --asset '{"Other":"tTBILL"}' --price 10425000 --timestamp "$TS"
invoke price_feed_b --id "$FEED_B" --source-account clearexit-updater -- set_price --caller clearexit-updater --asset '{"Other":"tTBILL"}' --price 104251000 --timestamp "$TS"
invoke price_feed_c --id "$FEED_C" --source-account clearexit-updater -- set_price --caller clearexit-updater --asset '{"Other":"tTBILL"}' --price 104249000000000 --timestamp "$TS"

invoke init_oracle_guard --id "$GUARD" --source-account "$ADMIN" -- initialize --admin "$ADMIN" --asset '{"Other":"tTBILL"}' --feeds "[\"$FEED_A\",\"$FEED_B\",\"$FEED_C\"]" --quorum 2 --max_age_sec 604800 --max_deviation_bps 200
invoke init_vault --id "$VAULT" --source-account "$ADMIN" -- initialize --admin "$ADMIN" --rwa_token "$TBILL" --usdc_token "$TUSDC" --oracle_guard "$GUARD" --fee_bps 25 --min_liquidity_bps 1000 --quarantine_bps 500 --timelock_sec 60

for who in "$VAULT" clearexit-holder clearexit-lp1 clearexit-lp2 clearexit-demo; do
  invoke "allowlist_$who" --id "$TBILL" --source-account "$ADMIN" -- set_allowlisted --account "$who" --allowed
done

latest_ledger() {
  curl -sf https://horizon-testnet.stellar.org/ | python3 -c 'import json,sys; print(json.load(sys.stdin)["history_latest_ledger"])'
}
EXP="$(( $(latest_ledger) + 500000 ))"

echo "== Scenario 1: LP deposits"
invoke s1_mint_usdc_lp1 --id "$TUSDC" --source-account "$ADMIN" -- mint --to clearexit-lp1 --amount 300000000000
invoke s1_mint_usdc_lp2 --id "$TUSDC" --source-account "$ADMIN" -- mint --to clearexit-lp2 --amount 200000000000
invoke s1_approve_lp1 --id "$TUSDC" --source-account clearexit-lp1 -- approve --from clearexit-lp1 --spender "$VAULT" --amount 300000000000 --expiration_ledger "$EXP"
invoke s1_approve_lp2 --id "$TUSDC" --source-account clearexit-lp2 -- approve --from clearexit-lp2 --spender "$VAULT" --amount 200000000000 --expiration_ledger "$EXP"
invoke s1_deposit_lp1 --id "$VAULT" --source-account clearexit-lp1 -- deposit_usdc --lp clearexit-lp1 --usdc_amount 300000000000
invoke s1_deposit_lp2 --id "$VAULT" --source-account clearexit-lp2 -- deposit_usdc --lp clearexit-lp2 --usdc_amount 200000000000

echo "== Scenario 2: redeem + CAP-84 redeem_muxed"
HOLDER_ADDR="$(stellar keys public-key clearexit-holder)"
HOLDER_HEX="$(stellar strkey decode "$HOLDER_ADDR" | python3 -c 'import json,sys; print(json.load(sys.stdin)["public_key_ed25519"])')"
MUXED="$(stellar strkey encode "{\"muxed_account_ed25519\":{\"id\":42001,\"ed25519\":\"$HOLDER_HEX\"}}")"
echo "  muxed payout address: $MUXED"
invoke s2_mint_tbill_holder --id "$TBILL" --source-account "$ADMIN" -- mint --to clearexit-holder --amount 200000000000
invoke s2_approve_holder --id "$TBILL" --source-account clearexit-holder -- approve --from clearexit-holder --spender "$VAULT" --amount 200000000000 --expiration_ledger "$EXP"
invoke s2_redeem --id "$VAULT" --source-account clearexit-holder -- redeem --from clearexit-holder --rwa_amount 50000000000 --min_usdc_out 0
invoke s2_redeem_muxed --id "$VAULT" --source-account clearexit-holder -- redeem_muxed --from clearexit-holder --to "$MUXED" --rwa_amount 30000000000 --min_usdc_out 0

echo "== Scenario 3: oracle manipulation"
TS="$(date +%s)"
invoke s3_push_manipulated_feed_a --id "$FEED_A" --source-account clearexit-updater -- set_price --caller clearexit-updater --asset '{"Other":"tTBILL"}' --price 11988750 --timestamp "$TS"
invoke s3_evaluate_and_trip --id "$GUARD" --source-account clearexit-demo -- evaluate_and_trip
set +e
stellar contract invoke --network "$NETWORK" --send=no --id "$VAULT" --source-account clearexit-holder -- redeem --from clearexit-holder --rwa_amount 10000000000 --min_usdc_out 0 >"$LOG_DIR/s3_redeem_rejected_sim.log" 2>&1
set -e
grep -q 'Error(Contract, #5)' "$LOG_DIR/s3_redeem_rejected_sim.log"
echo "  redeem rejected as expected: HostError: Error(Contract, #5)"
TS="$(date +%s)"
invoke s3_restore_feed_a --id "$FEED_A" --source-account clearexit-updater -- set_price --caller clearexit-updater --asset '{"Other":"tTBILL"}' --price 10425000 --timestamp "$TS"
invoke s3_reset_circuit_breaker --id "$GUARD" --source-account "$ADMIN" -- reset_circuit_breaker

echo "== Scenario 4: clawback, quarantine, LP exit"
invoke s4_clawback_vault --id "$TBILL" --source-account "$ADMIN" -- clawback --from "$VAULT" --amount 16000000000
invoke s4_reconcile_clawback --id "$VAULT" --source-account clearexit-demo -- reconcile_clawback
invoke s4_lp2_withdraw_while_quarantined --id "$VAULT" --source-account clearexit-lp2 -- withdraw_usdc --lp clearexit-lp2 --shares 50000000000
invoke s4_clear_quarantine --id "$VAULT" --source-account "$ADMIN" -- clear_quarantine
TS="$(date +%s)"
invoke s4_refresh_feed_a --id "$FEED_A" --source-account clearexit-updater -- set_price --caller clearexit-updater --asset '{"Other":"tTBILL"}' --price 10425000 --timestamp "$TS"
invoke s4_refresh_feed_b --id "$FEED_B" --source-account clearexit-updater -- set_price --caller clearexit-updater --asset '{"Other":"tTBILL"}' --price 104251000 --timestamp "$TS"
invoke s4_refresh_feed_c --id "$FEED_C" --source-account clearexit-updater -- set_price --caller clearexit-updater --asset '{"Other":"tTBILL"}' --price 104249000000000 --timestamp "$TS"

echo "== Write deployment/testnet.json"
python3 "$ROOT/scripts/write_deployment.py" \
  --feed-a "$FEED_A" --feed-b "$FEED_B" --feed-c "$FEED_C" \
  --tbill "$TBILL" --tusdc "$TUSDC" --guard "$GUARD" --vault "$VAULT" \
  --muxed "$MUXED"

echo "== Audit"
python3 tools/check.py
