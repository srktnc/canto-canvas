import 'dart:io';
import 'dart:ui';
import 'dart:typed_data';

const w = 1280;
const h = 800;

int offset(int frame, int i, String mode) {
  if (mode == 'Static') return 0;
  final tick = 60 - (frame % 120 - 60).abs();
  return mode == 'Tiles' && i.isOdd ? 60 - tick : tick;
}

void verify(ByteData data, int n, int frame, String mode) {
  if (data.lengthInBytes != w * h * 4) throw StateError('wrong size');
  int pixel(int x, int y) => data.getUint32((y * w + x) * 4);
  for (var i = 0; i < n; ++i) {
    final x = 40 + i % 40 * 30;
    final y = 50 + i ~/ 40 * 27 + offset(frame, i, mode) ~/ 5;
    for (final (dx, dy) in [(13, 11), (13, 1), (13, 21), (1, 11), (24, 11)]) {
      if (pixel(x + dx, y + dy) != 0xae99ffff)
        throw StateError('missing tile $i');
    }
    for (final (dx, dy) in [(0, 0), (27, 11), (13, 24)]) {
      if (pixel(x + dx, y + dy) != 0x000000ff) throw StateError('gap $i');
    }
  }
  var area = 0;
  for (var i = 2; i < data.lengthInBytes; i += 4) {
    if (data.getUint8(i) > 127) area++;
  }
  if (area < n * 565 || area > n * 590) throw StateError('coverage $area');
}

Future<void> main() async {
  try {
    final paint = Paint()..color = const Color(0xffae99ff);
    for (final n in [100, 1000]) {
      for (final mode in ['Static', 'Group', 'Tiles']) {
        final times = <int>[];
        for (final frame in [0, 60, for (var i = 100; i < 240; i++) i]) {
          final timer = Stopwatch()..start();
          final recorder = PictureRecorder();
          final canvas = Canvas(recorder);
          canvas.drawColor(const Color(0xff000000), BlendMode.src);
          for (var i = 0; i < n; i++) {
            final rect = Rect.fromLTWH(40.0 + i % 40 * 30,
                50.0 + i ~/ 40 * 27 + offset(frame, i, mode) / 5, 26, 23);
            canvas.drawRRect(
                RRect.fromRectAndRadius(rect, const Radius.circular(5)), paint);
          }
          final picture = recorder.endRecording();
          final image = await picture.toImage(w, h);
          final data =
              (await image.toByteData(format: ImageByteFormat.rawRgba))!;
          image.dispose();
          picture.dispose();
          timer.stop();
          if (frame <= 60) verify(data, n, frame, mode);
          if (frame >= 120) times.add(timer.elapsedMicroseconds);
        }
        times.sort();
        stdout.writeln(
            '$n,$mode,flutter-readback,${times[59] / 1000},${times[113] / 1000}');
      }
    }
    await stdout.flush();
    exit(0);
  } catch (error, stack) {
    stderr.writeln('$error\n$stack');
    exit(1);
  }
}
