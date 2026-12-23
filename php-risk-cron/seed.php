<?php

$count = isset($argv[1]) ? (int) $argv[1] : 20000;
$dbPath = __DIR__ . '/../shared/database.sqlite';

if (!is_dir(dirname($dbPath))) {
    mkdir(dirname($dbPath), 0777, true);
}

$pdo = new PDO('sqlite:' . $dbPath);
$pdo->setAttribute(PDO::ATTR_ERRMODE, PDO::ERRMODE_EXCEPTION);
$pdo->exec(file_get_contents(__DIR__ . '/schema.sql'));
$pdo->exec('DELETE FROM findings');

mt_srand(42);

$pdo->beginTransaction();
$stmt = $pdo->prepare(
    'INSERT INTO findings (title, severity, likelihood, days_open, repeat_count, created_at, updated_at)
     VALUES (:title, :severity, :likelihood, :days_open, :repeat_count, :now, :now)'
);

$now = date('c');

for ($i = 1; $i <= $count; $i++) {
    $severity = mt_rand(1, 5);
    $likelihood = mt_rand(1, 5);
    $daysOpen = mt_rand(0, 400);
    $repeatCount = mt_rand(0, 6);

    $stmt->execute([
        ':title' => "Finding #{$i}",
        ':severity' => $severity,
        ':likelihood' => $likelihood,
        ':days_open' => $daysOpen,
        ':repeat_count' => $repeatCount,
        ':now' => $now,
    ]);
}

$pdo->commit();

echo "Seeded {$count} findings into {$dbPath}\n";
