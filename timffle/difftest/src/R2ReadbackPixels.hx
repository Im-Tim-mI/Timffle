import flash.display.BitmapData;
import flash.display.Sprite;
import flash.geom.Matrix;
import flash.geom.Rectangle;
import flash.utils.ByteArray;

/**
 * getPixel / getPixels right after BitmapData.draw: the pixels the CPU reads back from a bitmap the GPU just drew.
 * Golden from real Flash 32. Every colour here premultiplies exactly (alpha 0xFF, or 0x55 with channels 0xFF/0x33/0x00),
 * so the values do not depend on rounding. Lines starting with "~" are timings (ignored by compare.py).
 */
class R2ReadbackPixels {
	static function hex(v:UInt):String {
		var s = StringTools.hex(v, 8);
		return s;
	}

	static function scene():Sprite {
		var s = new Sprite();
		s.graphics.beginFill(0x336699);
		s.graphics.drawRect(4, 4, 30, 20);
		s.graphics.endFill();
		s.graphics.beginFill(0xFF8800);
		s.graphics.drawRect(40, 24, 20, 20);
		s.graphics.endFill();
		s.graphics.beginFill(0x00AA55);
		s.graphics.drawRect(8, 32, 24, 12);
		s.graphics.endFill();
		return s;
	}

	static function dump(label:String, bd:BitmapData, step:Int) {
		H.log(label);
		var y = 0;
		while (y < bd.height) {
			var row = [];
			var x = 0;
			while (x < bd.width) {
				row.push(hex(bd.getPixel32(x, y)));
				x += step;
			}
			H.log("  y=" + y + ": " + row.join(" "));
			y += step;
		}
	}

	static function checksum(label:String, bd:BitmapData, r:Rectangle) {
		var bytes:ByteArray = bd.getPixels(r);
		bytes.position = 0;
		var sum:UInt = 0;
		var x:UInt = 0;
		var i = 0;
		while (bytes.bytesAvailable > 0) {
			var b = bytes.readUnsignedByte();
			sum = (sum + b * (i % 251 + 1)) & 0xFFFFFF;
			x ^= b << ((i % 4) * 8);
			i++;
		}
		H.log(label + ": " + bytes.length + " bytes sum=" + hex(sum) + " xor=" + hex(x));
	}

	static function main() {
		H.init("r2readback", 30000);

		var bd = new BitmapData(64, 48, true, 0x00000000);
		bd.draw(scene());
		dump("after draw (every 4th pixel)", bd, 4);
		checksum("getPixels all", bd, bd.rect);
		checksum("getPixels sub (5,7)-(24,18)", bd, new Rectangle(5, 7, 19, 11));

		// Exact semi-transparent values on top of the drawn picture, then read again.
		bd.fillRect(new Rectangle(50, 2, 10, 6), 0x55FF3300);
		bd.setPixel32(1, 1, 0x55FF3300);
		bd.setPixel32(2, 1, 0x5500FF33);
		bd.draw(scene(), new Matrix(0.5, 0, 0, 0.5, 30, 0));
		H.log("corner: " + hex(bd.getPixel32(1, 1)) + " " + hex(bd.getPixel32(2, 1)) + " " + hex(bd.getPixel32(55, 4)) + " " + hex(bd.getPixel(55, 4)));
		dump("after fillRect + second draw", bd, 4);
		checksum("getPixels all 2", bd, bd.rect);

		// Opaque bitmap: getPixel32 reports alpha 0xFF.
		var opaque = new BitmapData(32, 16, false, 0xFFFFFF);
		opaque.draw(scene(), new Matrix(0.5, 0, 0, 0.5, 0, 0));
		dump("opaque after draw", opaque, 4);

		// Timings (not compared): a draw followed by a read, repeated — every read needs the GPU result.
		var s = scene();
		var t0 = flash.Lib.getTimer();
		var acc:UInt = 0;
		for (i in 0...40) {
			bd.draw(s, new Matrix(1, 0, 0, 1, i % 5, 0));
			acc ^= bd.getPixel32(10 + (i % 5), 10);
		}
		var t1 = flash.Lib.getTimer();
		H.log("~ 40 x (draw + getPixel32): " + (t1 - t0) + " ms, xor " + hex(acc));
		var big = new BitmapData(512, 512, true, 0);
		t0 = flash.Lib.getTimer();
		for (i in 0...20) {
			big.draw(s, new Matrix(4, 0, 0, 4, i, 0));
			acc ^= big.getPixel32(100, 100);
		}
		t1 = flash.Lib.getTimer();
		H.log("~ 20 x (draw + getPixel32) on 512x512: " + (t1 - t0) + " ms, xor " + hex(acc));

		H.done();
	}
}
