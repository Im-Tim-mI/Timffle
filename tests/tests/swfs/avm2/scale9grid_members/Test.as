// Timffle: DisplayObject.scale9Grid as Flash Player 32 does it (the expected
// output was traced on Flash Player 32):
// - the getter truncates x, y, width and height toward zero to whole pixels;
// - the setter wants the grid strictly inside the object's own fills plus each
//   direct child's own fills in the child's coordinates (child position,
//   scale and rotation ignored, grandchildren ignored, strokes ignored), with
//   width and height above zero; otherwise #2004 is thrown but the rectangle
//   is still stored (the getter reports it) and the object is not sliced;
// - null clears; the Stage throws #2071.
package {
    import flash.display.BitmapData;
    import flash.display.Shape;
    import flash.display.Sprite;
    import flash.geom.Rectangle;

    public class Test extends Sprite {
        private function filled(x:Number, y:Number, w:Number, h:Number):Sprite {
            var s:Sprite = new Sprite();
            s.graphics.beginFill(0);
            s.graphics.drawRect(x, y, w, h);
            s.graphics.endFill();
            return s;
        }

        private function placed(x:Number, y:Number, w:Number, h:Number):Sprite {
            var s:Sprite = filled(0, 0, w, h);
            s.x = x;
            s.y = y;
            return s;
        }

        private function container(kid:Sprite):Sprite {
            var c:Sprite = new Sprite();
            c.addChild(kid);
            return c;
        }

        private function set(label:String, s:Sprite, r:Rectangle):void {
            var res:String;
            try {
                s.scale9Grid = r;
                res = "ok";
            } catch (e:Error) {
                res = "throws " + e.errorID + " " + (e is ArgumentError);
            }
            trace(label + " " + r + ": " + res + ", now " + s.scale9Grid);
        }

        private function piece():Sprite {
            var s:Sprite = new Sprite();
            s.graphics.beginFill(0x0000FF);
            s.graphics.drawRect(0, 0, 100, 50);
            s.graphics.endFill();
            s.graphics.beginFill(0xFF0000);
            s.graphics.drawRect(10, 10, 80, 30);
            s.graphics.endFill();
            return s;
        }

        private function render(label:String, s:Sprite):void {
            s.scaleX = 3;
            s.scaleY = 2;
            var p:Sprite = new Sprite();
            p.addChild(s);
            var bd:BitmapData = new BitmapData(300, 100, false, 0x00FF00);
            bd.draw(p);
            var out:String = "";
            for each (var pt:Array in [[5, 50], [15, 50], [35, 50], [150, 5], [150, 15], [150, 25]]) {
                out += " " + pt + "=" + bd.getPixel(pt[0], pt[1]).toString(16);
            }
            trace("render " + label + ": grid " + s.scale9Grid + out);
        }

        public function Test() {
            var s:Sprite = new Sprite();
            trace("default: " + s.scale9Grid);
            set("empty", s, new Rectangle(1, 1, 2, 2));
            var sh:Shape = new Shape();
            try {
                sh.scale9Grid = new Rectangle(1, 1, 2, 2);
                trace("empty shape: ok");
            } catch (e:Error) {
                trace("empty shape: throws " + e.errorID + ", now " + sh.scale9Grid);
            }

            // Getter truncation, on a 150x150 sprite around the origin.
            var fractions:Array = [
                [10.3, 10.5, 20.7, 30.49], [10.5, 11.5, 20.5, 20.5], [12.5, 13.5, 0.5, 0.25],
                [-20.3, -20.5, 10.6, 10.5], [-20.5, -21.5, 11.5, 12.5], [13.25, 13.25, 26.4, 25.6],
                [0.05, 0.95, 50.05, 49.95], [-0.5, -0.5, 1, 1], [10.75, 10.25, 0.4, 0.6],
                [10, 10, 0.05, 5], [10, 10, 5, 0.05], [10.123, 10.126, 20, 20]
            ];
            for each (var f:Array in fractions) {
                s = filled(-50, -50, 150, 150);
                set("fraction", s, new Rectangle(f[0], f[1], f[2], f[3]));
                s.scaleX = 2;
                trace("  after scaleX 2: " + s.scale9Grid);
            }

            // Validation on a 100x50 sprite, with and without an earlier grid.
            var cases:Array = [
                new Rectangle(10, 10, 80, 30), new Rectangle(-1, 0, 10, 10), new Rectangle(0, 0, 101, 10),
                new Rectangle(0, 0, 10, 51), new Rectangle(10, 10, -5, 5), new Rectangle(10, 10, 5, -5),
                new Rectangle(95, 45, 10, 10), new Rectangle(0, 0, 100, 50), new Rectangle(0, 10, 10, 10),
                new Rectangle(90, 10, 10, 10), new Rectangle(10, 0, 10, 10), new Rectangle(10, 40, 10, 10),
                new Rectangle(50, 25, 0, 0), new Rectangle(50, 25, 0, 5), new Rectangle(50, 25, 5, 0),
                new Rectangle(0.05, 0.05, 99.9, 49.9), new Rectangle(200, 200, 10, 10),
                new Rectangle(-10, -10, 5, 5), new Rectangle(-0.55, 10.37, 10.73, 10.5),
                new Rectangle(10.37, 10.37, 0, 5.55), new Rectangle(0, 0, 100.05, 50)
            ];
            for each (var r:Rectangle in cases) {
                s = filled(0, 0, 100, 50);
                s.scale9Grid = new Rectangle(20, 20, 30, 10);
                set("with grid", s, r);
                set("fresh", filled(0, 0, 100, 50), r);
            }

            // Edges of a sprite drawn at -50..100.
            for each (r in [new Rectangle(-50, -40, 10, 10), new Rectangle(90, -40, 10, 10),
                    new Rectangle(-40, -50, 10, 10), new Rectangle(-40, 90, 10, 10),
                    new Rectangle(-49.95, -40, 10, 10), new Rectangle(89.95, -40, 10, 10),
                    new Rectangle(-49.95, -49.95, 149.9, 149.9), new Rectangle(-50, -40, 150, 10)]) {
                set("edge", filled(-50, -50, 150, 150), r);
            }

            // Strokes do not count.
            var ln:Sprite = new Sprite();
            ln.graphics.lineStyle(10, 0);
            ln.graphics.drawRect(0, 0, 100, 50);
            trace("stroke bounds " + ln.getBounds(ln));
            set("stroke", ln, new Rectangle(-3, 10, 5, 5));
            set("stroke", ln, new Rectangle(1, 10, 5, 5));

            // Children count by their own fills in their own coordinates.
            set("kid@20,20 near origin", container(placed(20, 20, 100, 50)), new Rectangle(5, 5, 5, 5));
            set("kid@20,20 origin edge", container(placed(20, 20, 100, 50)), new Rectangle(0, 5, 5, 5));
            set("kid@20,20 inside kid", container(placed(20, 20, 100, 50)), new Rectangle(30, 30, 5, 5));
            set("kid@20,20 kid right edge", container(placed(20, 20, 100, 50)), new Rectangle(110, 30, 10, 5));
            set("kid@-50,-50 inside kid", container(placed(-50, -50, 100, 50)), new Rectangle(-10, -10, 5, 5));
            set("kid@200,200 near origin", container(placed(200, 200, 100, 50)), new Rectangle(5, 5, 5, 5));
            set("kid@200,200 inside kid", container(placed(200, 200, 100, 50)), new Rectangle(210, 210, 5, 5));
            var c:Sprite = container(placed(20, 20, 100, 50));
            c.addChild(placed(-80, -80, 10, 10));
            set("two kids gap", c, new Rectangle(-20, -20, 5, 5));
            var shapeKid:Shape = new Shape();
            shapeKid.graphics.beginFill(0);
            shapeKid.graphics.drawRect(0, 0, 100, 50);
            shapeKid.graphics.endFill();
            shapeKid.x = 20;
            shapeKid.y = 20;
            c = new Sprite();
            c.addChild(shapeKid);
            set("shape kid", c, new Rectangle(5, 5, 5, 5));
            var scaled:Sprite = placed(0, 0, 100, 50);
            scaled.scaleX = 2;
            set("kid scaleX 2 at 150", container(scaled), new Rectangle(150, 10, 5, 5));
            set("kid scaleX 2 at 90", container(scaled), new Rectangle(90, 10, 5, 5));
            var turned:Sprite = placed(0, 0, 100, 50);
            turned.rotation = 90;
            set("kid rot 90 (10,10)", container(turned), new Rectangle(10, 10, 5, 5));
            set("kid rot 90 (-40,60)", container(turned), new Rectangle(-40, 60, 5, 5));
            var mid:Sprite = new Sprite();
            mid.x = 300;
            mid.addChild(placed(40, 40, 100, 50));
            set("grandkid", container(mid), new Rectangle(45, 45, 5, 5));
            var off:Sprite = filled(30, 30, 100, 50);
            off.x = 500;
            set("kid fill 30..130 (5,5)", container(off), new Rectangle(5, 5, 5, 5));
            set("kid fill 30..130 (40,40)", container(off), new Rectangle(40, 40, 5, 5));
            var hidden:Sprite = placed(0, 0, 100, 50);
            hidden.visible = false;
            set("invisible kid", container(hidden), new Rectangle(10, 10, 5, 5));
            var g:Sprite = filled(20, 20, 100, 50);
            set("own fill near origin", g, new Rectangle(5, 5, 5, 5));
            g.addChild(placed(-80, -80, 10, 10));
            set("own fill + kid near origin", g, new Rectangle(5, 5, 5, 5));
            set("own fill + kid near kid", g, new Rectangle(-75, -75, 2, 2));
            var both:Sprite = filled(0, 0, 100, 50);
            both.addChild(placed(150, 0, 10, 10));
            set("own fill + kid in kid area", both, new Rectangle(140, 2, 5, 5));
            set("container far away", container(placed(20, 0, 100, 50)), new Rectangle(500, 500, 5, 5));
            set("container with empty kid", container(new Sprite()), new Rectangle(1, 1, 2, 2));

            // Rendering: a rejected grid is stored but not used.
            s = piece();
            s.scale9Grid = new Rectangle(10, 10, 80, 30);
            render("valid", s);
            render("none", piece());
            s = piece();
            set("render", s, new Rectangle(0, 0, 100, 50));
            render("rejected exact", s);
            s = piece();
            set("render", s, new Rectangle(10, 10, 0, 30));
            render("rejected zero width", s);
            s = piece();
            s.scale9Grid = new Rectangle(10, 10, 80, 30);
            set("render", s, new Rectangle(-10, 10, 50, 30));
            render("valid then rejected", s);
            s = piece();
            s.scale9Grid = new Rectangle(10.5, 10.5, 79.5, 29.5);
            render("fractional", s);

            // Copies, clearing, transforms, graphics.clear().
            s = filled(0, 0, 100, 50);
            s.scale9Grid = new Rectangle(10, 10, 80, 30);
            var copy:Rectangle = s.scale9Grid;
            copy.x = 99;
            trace("copy: " + s.scale9Grid);
            s.scaleX = 3;
            s.scaleY = 2;
            trace("scaled size: " + s.width + "x" + s.height + ", grid " + s.scale9Grid);
            s.rotation = 45;
            trace("rotated grid kept: " + s.scale9Grid);
            s.graphics.clear();
            trace("after clear: " + s.scale9Grid);
            s.scale9Grid = null;
            trace("cleared: " + s.scale9Grid);

            try {
                stage.scale9Grid = new Rectangle(0, 0, 1, 1);
                trace("stage: accepted");
            } catch (e:Error) {
                trace("stage: " + e.errorID);
            }
            trace("stage get: " + stage.scale9Grid);
        }
    }
}
