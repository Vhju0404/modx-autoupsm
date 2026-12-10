param(
    [string]$ApiBase = "http://127.0.0.1:20279",
    [string]$ServerFilter = "",
    [string]$TagFilter = ""
)

$ErrorActionPreference = "Stop"
$resp = Invoke-RestMethod -Method Post -Uri "$ApiBase/api/GetLiveSnapshot" -ContentType "application/json" -Body '{"args":[]}' -TimeoutSec 8
$snap = $resp.result
$rows = @($snap.rows)
if ($ServerFilter) {
    $rows = @($rows | Where-Object { $_.account.server_id -eq $ServerFilter })
}
if ($TagFilter) {
    $rows = @($rows | Where-Object { $_.account.tag -eq $TagFilter })
}

$now = (Get-Date).ToString("HH:mm:ss")
Write-Output "[$now] LIVE INVARIANT CHECK count=$($rows.Count) server='$ServerFilter' tag='$TagFilter'"
$deadlocks = 0
$totalPickTx = 0
$totalPickOk = 0
$doneCount = 0

foreach ($r in $rows) {
    $a = $r.account
    $rt = $r.runtime
    $pickTx = [int]($rt.pick_tx)
    $pickOk = [int]($rt.pick_ok)
    $rp = [int]($rt.reset_point_count)
    $bl = [int]($rt.mob_blacklist_count)
    $totalPickTx += $pickTx
    $totalPickOk += $pickOk
    if ($rt.fsm_state -eq "DONE" -or $rt.task_id -ge 17) { $doneCount++ }
    $isDeadlock = ($rt.running -and $rt.connected -and ($rt.fsm_state -eq "FARM" -or $rt.fsm_state -eq "QUEST") -and [string]::IsNullOrEmpty($rt.target_mob) -and [int]$rt.last_exp_sec -ge 45)
    if ($isDeadlock) { $deadlocks++ }
    $flagStr = if ($isDeadlock) { " [DEADLOCK!]" } else { "" }
    Write-Output ("  {0} ({1}) {2} | map={3}({4}) K{5} pos=({6},{7}) | NV#{8}.{9} {10} | SM={11} gold={12} bag={13}/{14} tdlt={15} | hits={16} exp={17}s mob='{18}' | pick={19}/{20} rp={21} bl={22} | {23}{24}" -f `
        $a.username, $a.server_id, $rt.fsm_state, $rt.map_name, $rt.map_id, $rt.zone_id, $rt.cx, $rt.cy, `
        $rt.task_id, $rt.task_index, $rt.task_title, $rt.power, $rt.gold, $rt.bag_used, $rt.bag_max, `
        $rt.has_tdlt_active, $rt.total_hits, $rt.last_exp_sec, $rt.target_mob, `
        $pickOk, $pickTx, $rp, $bl, $rt.status_text, $flagStr)
}
$ratio = if ($totalPickTx -gt 0) { [math]::Round(100.0 * $totalPickOk / $totalPickTx, 1) } else { 0.0 }
Write-Output ("SUMMARY: done={0}/{1} deadlocks={2} pick_ok/tx={3}/{4} ({5}%)" -f $doneCount, $rows.Count, $deadlocks, $totalPickOk, $totalPickTx, $ratio)
