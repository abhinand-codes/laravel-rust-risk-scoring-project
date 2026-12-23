<?php

$dbPath = __DIR__ . '/../shared/database.sqlite';
$pdo = new PDO('sqlite:' . $dbPath);
$pdo->setAttribute(PDO::ATTR_ERRMODE, PDO::ERRMODE_EXCEPTION);

function compute_risk_score(int $severity, int $likelihood, int $daysOpen, int $repeatCount): float
{
    $timeFactor = min($daysOpen / 30.0, 5.0);

    return $severity * 3.0 + $likelihood * 2.5 + $timeFactor * 2.0 + $repeatCount * 1.5;
}

$started = microtime(true);
$processed = 0;
$chunkSize = 500;
$lastId = 0;

$selectStmt = $pdo->prepare(
    'SELECT id, severity, likelihood, days_open, repeat_count
     FROM findings
     WHERE id > :last_id
     ORDER BY id
     LIMIT :limit'
);

$updateStmt = $pdo->prepare(
    'UPDATE findings SET risk_score = :score, scored_at = :now, updated_at = :now WHERE id = :id'
);

$pdo->beginTransaction();

while (true) {
    $selectStmt->bindValue(':last_id', $lastId, PDO::PARAM_INT);
    $selectStmt->bindValue(':limit', $chunkSize, PDO::PARAM_INT);
    $selectStmt->execute();

    $rows = $selectStmt->fetchAll(PDO::FETCH_ASSOC);

    if (count($rows) === 0) {
        break;
    }

    $now = date('c');

    foreach ($rows as $row) {
        $score = compute_risk_score(
            (int) $row['severity'],
            (int) $row['likelihood'],
            (int) $row['days_open'],
            (int) $row['repeat_count']
        );

        $updateStmt->execute([
            ':score' => $score,
            ':now' => $now,
            ':id' => $row['id'],
        ]);

        $processed++;
        $lastId = (int) $row['id'];
    }
}

$pdo->commit();

$elapsed = microtime(true) - $started;
$rate = $elapsed > 0 ? $processed / $elapsed : 0;

printf(
    "Recomputed risk scores for %d findings in %.3fs (%.1f findings/sec).\n",
    $processed,
    $elapsed,
    $rate
);
