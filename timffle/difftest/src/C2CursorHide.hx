import flash.display.BitmapData;
import flash.geom.Point;
import flash.ui.Mouse;
import flash.ui.MouseCursorData;
import flash.Vector;

/** Mouse.hide()/show() with an animated registered cursor: the selected cursor name
 * (Mouse.cursor) survives hide/show and re-registration; hide does not change it. */
class C2CursorHide {
	static function data(frames:Int, rate:Float):MouseCursorData {
		var d = new MouseCursorData();
		var v = new Vector<BitmapData>();
		for (i in 0...frames)
			v.push(new BitmapData(16, 16, true, 0x80FF0000 + i));
		d.data = v;
		d.hotSpot = new Point(2, 3);
		d.frameRate = rate;
		return d;
	}

	static function main() {
		H.init("c2cursor_hide");
		H.log("supportsCursor=" + Mouse.supportsCursor);
		H.log("~ supportsNativeCursor=" + Mouse.supportsNativeCursor);
		H.log("cursor0=" + Mouse.cursor);
		H.attempt("register", function() Mouse.registerCursor("anim", data(3, 10)));
		Mouse.cursor = "anim";
		H.log("cursor1=" + Mouse.cursor);
		Mouse.hide();
		H.log("hidden cursor=" + Mouse.cursor);
		Mouse.cursor = "anim";
		H.log("hidden reselect=" + Mouse.cursor);
		H.attempt("re-register while hidden", function() Mouse.registerCursor("anim", data(2, 0)));
		H.log("hidden re-registered=" + Mouse.cursor);
		Mouse.cursor = "arrow";
		H.log("hidden arrow=" + Mouse.cursor);
		Mouse.cursor = "anim";
		Mouse.hide();
		Mouse.hide();
		Mouse.show();
		H.log("shown cursor=" + Mouse.cursor);
		Mouse.show();
		H.log("shown twice=" + Mouse.cursor);
		Mouse.hide();
		H.attempt("unregister while hidden", function() Mouse.unregisterCursor("anim"));
		H.log("hidden unregistered=" + Mouse.cursor);
		Mouse.show();
		H.log("shown after unregister=" + Mouse.cursor);
		// a few frames later: still the same, then report
		var n = 0;
		flash.Lib.current.addEventListener(flash.events.Event.ENTER_FRAME, function(_) {
			if (++n == 6) {
				H.log("after frames=" + Mouse.cursor);
				H.done();
			}
		});
	}
}
