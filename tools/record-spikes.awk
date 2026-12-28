# Spikes in a `sidestick record` CSV: per axis, a jump of more than JUMP (on -1 .. 1) between two reports that comes
# back within BACK of where it left within K reports. Also each axis's range, its distinct values and the biggest step.
# Usage: awk -F, -v JUMP=0.03 -v BACK=0.02 -v K=8 -f tools/record-spikes.awk file.csv (Git Bash on the PC)
BEGIN { if (!JUMP) JUMP = 0.03; if (!BACK) BACK = 0.02; if (!K) K = 8 }
/^# axis / { sub(/^# axis /, ""); split($0, a, ":"); names[++na] = a[1]; split($0, r, "logical "); split(r[2], lh, " \\.\\. "); lo[na] = lh[1]; hi[na] = lh[2]; next }
/^#/ || /^us,/ { next }
{
    n++; t[n] = $1
    for (i = 1; i <= na; i++) { c = 3 + i; if ($c != "") { v[i, n] = ($c - lo[i]) / (hi[i] - lo[i]) * 2 - 1; seen[i, $c] = 1 } else v[i, n] = (n > 1 ? v[i, n - 1] : 0) }
}
END {
    printf "%d reports over %.1f s\n", n, (t[n] - t[1]) / 1e6
    for (i = 1; i <= na; i++) {
        mn = 9; mx = -9; big = 0; distinct = 0; spikes = 0
        for (k in seen) { split(k, kk, SUBSEP); if (kk[1] == i) distinct++ }
        for (j = 1; j <= n; j++) {
            x = v[i, j]; if (x < mn) mn = x; if (x > mx) mx = x
            if (j > 1) { d = x - v[i, j - 1]; if (d < 0) d = -d; if (d > big) big = d }
        }
        for (j = 2; j <= n - K; j++) {
            a0 = v[i, j - 1]; d = v[i, j] - a0; if (d < 0) d = -d
            if (d <= JUMP) continue
            for (m = 1; m <= K; m++) {
                e = v[i, j + m] - a0; if (e < 0) e = -e
                if (e < BACK) {
                    spikes++
                    if (spikes <= 5) {
                        line = sprintf("   %s spike at %.3f s:", names[i], t[j] / 1e6)
                        for (q = -1; q <= m; q++) line = line sprintf(" %+.3f", v[i, j + q])
                        print line
                    }
                    j += m; break
                }
            }
        }
        printf "%-7s range %+.4f .. %+.4f (%.3f %% of travel), %d values, biggest step %.3f %%, %d spikes\n", names[i], mn, mx, (mx - mn) * 50, distinct, big * 50, spikes
    }
}
