package {
    import flash.display.*;
    import flash.media.Video;
    import flash.text.TextField;
    import flash.text.engine.*;
    import flash.events.Event;
    public class ChildApi {
        public static function makeVideo():Video { return new Video(10, 10); }
        public static function makeTextLine():TextLine {
            var b:TextBlock = new TextBlock(new TextElement("hi", new ElementFormat()));
            return b.createTextLine(null, 100);
        }
        public static function makeTextField():TextField { return new TextField(); }
        public static function makeSprite():Sprite { return new Sprite(); }
        public static function makeShape():Shape { return new Shape(); }
        public static function makeBitmap():Bitmap { return new Bitmap(new BitmapData(2, 2)); }
        public static function addStage(stage:Stage, fn:Function):void { stage.addEventListener(Event.ENTER_FRAME, fn); }
    }
}
