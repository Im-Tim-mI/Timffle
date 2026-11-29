package {
    import flash.display.*;
    import flash.events.Event;
    import flash.media.Video;
    import flash.net.URLRequest;
    import flash.system.ApplicationDomain;
    import flash.system.LoaderContext;
    import flash.text.TextField;
    import flash.text.engine.*;
    public class Parent extends Sprite {
        private var loader:Loader = new Loader();
        private var counts:Object = {};
        private var keep:Array = [];
        private var frames:int = 0;
        public function Parent() {
            loader.contentLoaderInfo.addEventListener(Event.INIT, onInit);
            loader.load(new URLRequest("Child.swf"), new LoaderContext(false, ApplicationDomain.currentDomain));
            addChild(loader);
        }
        private function counter(key:String):Function {
            counts[key] = 0;
            return function(e:Event):void { counts[key]++; };
        }
        private function watch(key:String, d:DisplayObject):void {
            d.addEventListener(Event.ENTER_FRAME, counter(key));
            keep.push(d);
        }
        private function report():String {
            var keys:Array = [];
            for (var k:String in counts) keys.push(k);
            keys.sort();
            var s:String = "";
            for each (k in keys) s += " " + k + "=" + (counts[k] > 0 ? "on" : "off");
            return s;
        }
        private function reset():void { for (var k:String in counts) counts[k] = 0; }
        private function onInit(e:Event):void {
            var api:Object = ApplicationDomain.currentDomain.getDefinition("ChildApi");
            watch("child_video", api.makeVideo());
            watch("child_textline", api.makeTextLine());
            watch("child_textfield", api.makeTextField());
            watch("child_sprite", api.makeSprite());
            watch("child_shape", api.makeShape());
            watch("child_bitmap", api.makeBitmap());
            watch("parent_video", new Video(10, 10));
            watch("parent_sprite", new Sprite());
            var tl:TextLine = new TextBlock(new TextElement("hi", new ElementFormat())).createTextLine(null, 100);
            watch("parent_textline", tl);
            // Same function on the Stage from both SWFs.
            var p1:Function = counter("stage_parent_then_child");
            stage.addEventListener(Event.ENTER_FRAME, p1);
            api.addStage(stage, p1);
            var p2:Function = counter("stage_child_then_parent");
            api.addStage(stage, p2);
            stage.addEventListener(Event.ENTER_FRAME, p2);
            var p3:Function = counter("stage_child_only");
            api.addStage(stage, p3);
            var p4:Function = counter("stage_parent_only");
            stage.addEventListener(Event.ENTER_FRAME, p4);
            addEventListener(Event.ENTER_FRAME, tick);
        }
        private function tick(e:Event):void {
            frames++;
            if (frames == 20) {
                trace("before:" + report());
                reset();
                loader.unloadAndStop(true);
            }
            if (frames == 50) trace("after:" + report());
        }
    }
}
