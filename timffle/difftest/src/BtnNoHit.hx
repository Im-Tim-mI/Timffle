import flash.display.DisplayObject;
import flash.display.Shape;
import flash.display.SimpleButton;
import flash.display.Sprite;
import flash.events.MouseEvent;

/** SimpleButton without a hit-test state. Each case is a button inside its own Sprite holder:
 * c0 hit = a copy of the up shape (control), c1 hit = null, c2 hit = empty Sprite,
 * c3 like c1 but the holder has mouseChildren = false, c4 like c1 but the button has mouseEnabled = false.
 * The driver clicks the centre of each up shape (and one point outside it). Logs which holder gets
 * over/down/click and the event target, using getQualifiedClassName (works across domains). */
class BtnNoHit {
	static function cls(o:Dynamic):String return untyped __global__["flash.utils.getQualifiedClassName"](o);

	static function box(color:Int, w:Int):Shape {
		var s = new Shape();
		s.graphics.beginFill(color);
		s.graphics.drawRect(-w / 2, -w / 2, w, w);
		s.graphics.endFill();
		return s;
	}

	static function main() {
		H.init("btn_nohit", 40000);
		var stage = flash.Lib.current.stage;
		var names = ["c0 hit=upcopy", "c1 hit=null", "c2 hit=emptySprite", "c3 hit=null holder.mouseChildren=false", "c4 hit=null button.mouseEnabled=false", "c5 hit=upcopy button.mouseEnabled=false"];
		for (i in 0...6) {
			var holder = new Sprite();
			holder.name = "c" + i;
			holder.x = 80 + 160 * i;
			holder.y = 150;
			var hit:DisplayObject = switch (i) { case 0 | 5: box(0, 60); case 2: new Sprite(); default: null; };
			var b = new SimpleButton(box(0xCC3333, 60), box(0x33CC33, 80), box(0x3333CC, 60), hit);
			b.name = "b" + i;
			if (i == 4 || i == 5) b.mouseEnabled = false;
			if (i == 3) holder.mouseChildren = false;
			holder.addChild(b);
			flash.Lib.current.addChild(holder);
			var label = names[i];
			for (ty in [MouseEvent.MOUSE_OVER, MouseEvent.MOUSE_DOWN, MouseEvent.CLICK])
				holder.addEventListener(ty, function(e:MouseEvent) {
					H.log(label + ": " + e.type + " target=" + cls(e.target) + "#" + cast(e.target, DisplayObject).name + " button.state=" + (b.upState != null ? "up" : "?"));
				});
		}
		stage.addEventListener(MouseEvent.CLICK, function(e:MouseEvent) {
			if (e.target == stage) H.log("click on stage ~ at " + Math.round(stage.mouseX) + "," + Math.round(stage.mouseY));
		});
		H.log("ready");
		var n = 0;
		flash.Lib.current.addEventListener(flash.events.Event.ENTER_FRAME, function(_) { if (++n == 30 * 22) H.done(); });
	}
}
