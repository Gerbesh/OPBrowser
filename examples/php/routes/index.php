<?php
declare(strict_types=1);
header('Content-Type: text/html; charset=UTF-8');
header('Cache-Control: no-store');

function field(array $fields, string $key): string {
    $value = $fields[$key] ?? '';
    return is_string($value) ? trim($value) : '';
}

function html(string $s): string {
    return htmlspecialchars($s, ENT_QUOTES | ENT_SUBSTITUTE, 'UTF-8');
}

$post = $_SERVER['REQUEST_METHOD'] === 'POST';
$place = field($post ? $_POST : $_GET, 'place');
$note = $post ? field($_POST, 'note') : '';
?>
<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Выходной у воды</title>
<style>
* { box-sizing: border-box }
body { margin: 0; background: #e9f1f0; color: #14373b; font: 17px/1.5 "Segoe UI",sans-serif }
main { display: block; max-width: 760px; margin: 32px auto; padding: 0 18px }
header { display: block; background: #11444a; color: white; padding: 25px 32px; border-radius: 16px }
small { color: #a4ead2; font-weight: bold; letter-spacing: 2px }
h1 { margin: 10px 0; font-size: 36px }
p { margin: 8px 0 }
section { display: block; background: white; margin-top: 16px; padding: 22px 32px; border-radius: 16px }
label { display: block; font-size: 19px; font-weight: bold; margin-bottom: 12px }
input,button { padding: 10px 14px; border-radius: 8px; font-size: 17px }
input { width: 60%; background: #f4f8f8; border: 1px solid #9dbebb }
button { margin-left: 8px; color: white; background: #07695b; border: 1px solid #07695b; cursor: pointer }
button:hover { background: #104747 }
output { display: block; padding: 12px 0; color: #00614b; font-weight: bold }
details { display: block; border-top: 1px solid #cfe0df; padding: 12px 0 }
summary { display: block; cursor: pointer; font-weight: bold }
time { color: #087567 }
@media (max-width: 560px) {
 main { margin: 12px auto }
 header,section { padding: 20px }
 h1 { font-size: 26px }
 input,button { display: block; width: 100%; margin: 8px 0 }
}
</style>
</head>
<body>
<main>
<header>
<small>ПЕШКОМ &nbsp; / &nbsp; МАРШРУТ 01</small>
<h1>Выходной у воды</h1>
<p>Прогулка от старой пристани до маяка. Два часа, четыре километра.</p>
</header>
<section>
<?php if ($place === ''): ?>
<form action="index.php" method="get">
<label for="place">Где встретимся?</label>
<input id="place" type="text" name="place" placeholder="Например, у моста">
<button type="submit">Выбрать место</button>
</form>
<?php else: ?>
<p>Место встречи</p>
<output><?= html($place) ?></output>
<?php if ($post): ?>
<p>Заметка к прогулке</p>
<output><?= html($note) ?></output>
<p>Это предварительный просмотр. Сервер не сохраняет заметки.</p>
<?php else: ?>
<form action="index.php" method="post">
<input type="hidden" name="place" value="<?= html($place) ?>">
<label for="note">Что берём с собой?</label>
<input id="note" type="text" name="note" placeholder="Термос и плед">
<button type="submit">Посмотреть</button>
</form>
<?php endif; ?>
<p><a href="index.php">Выбрать другое место</a></p>
<?php endif; ?>
</section>
<section>
<details name="walk" open>
<summary><time datetime="10:00">10:00</time> &nbsp; Старая пристань</summary>
<p>Встречаемся у лестницы. Идём по набережной мимо лодочных мастерских.</p>
</details>
<details name="walk">
<summary><time datetime="12:00">12:00</time> &nbsp; Южный маяк</summary>
<p>Поднимаемся на смотровую площадку. Рядом есть кафе и остановка автобуса.</p>
</details>
</section>
</main>
</body>
</html>
