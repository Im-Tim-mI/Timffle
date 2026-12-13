import flash.Lib;
import flash.events.Event;
import flash.events.NetStatusEvent;
import flash.net.NetConnection;
import flash.net.NetStream;

/** NetStream buffer bookkeeping on progressive FLV downloads (opt-2026-12 S1):
 * bufferLength / backBufferLength / NetStreamInfo buffer seconds and byte counts,
 * read at points that do not depend on download timing: 30 frames after the whole
 * file loaded while paused at the start, 30 frames after a seek while still
 * paused (Flash fills its own buffer for a while after Seek.Notify), and at
 * NetStream.Play.Stop. Two files: /asset/s1buffer.flv (video + onMetaData, 6.5 s,
 * keyframes every 667 ms) and /asset/s1audio.flv (MP3 audio + one video frame,
 * 1.05 s), both served in chunks so the download spans frames. */
class S1Buffer {
	static function r3(x:Float):String {
		return Std.string(Math.round(x * 1000) / 1000);
	}

	/** time to 2 decimals: a frame after Play.Stop Flash reports 6.533 or 6.534 for the same file. */
	static function r2(x:Float):String {
		return Std.string(Math.round(x * 100) / 100);
	}

	static function snap(label:String, ns:NetStream) {
		H.attempt(label, function() {
			var i = ns.info;
			H.log(label + " time=" + r2(ns.time) + " bufferLength=" + r3(ns.bufferLength) + " backBufferLength=" + r3(ns.backBufferLength)
				+ " bytes=" + ns.bytesLoaded + "/" + ns.bytesTotal
				+ " audio=" + r3(i.audioBufferLength) + "s/" + i.audioBufferByteLength
				+ " video=" + r3(i.videoBufferLength) + "s/" + i.videoBufferByteLength
				+ " data=" + r3(i.dataBufferLength) + "s/" + i.dataBufferByteLength);
		});
	}

	static function main() {
		H.init("s1buffer", 60000);
		runStream("video", "/asset/s1buffer.flv?chunks=4&cdelay=0.3", 2.0, function() {
			runStream("audio", "/asset/s1audio.flv?chunks=2&cdelay=0.3", 0.5, function() {
				H.done();
			});
		});
	}

	static function runStream(name:String, path:String, seekTo:Float, next:Void->Void) {
		var nc = new NetConnection();
		nc.connect(null);
		var ns = new NetStream(nc);
		ns.client = {
			onMetaData: function(o:Dynamic) H.log(name + " onMetaData duration=" + o.duration)
		};
		ns.bufferTime = 0.5;
		ns.inBufferSeek = true;
		ns.backBufferTime = 1.0;
		H.log(name + " bufferTime=" + ns.bufferTime + " inBufferSeek=" + ns.inBufferSeek + " backBufferTime=" + ns.backBufferTime);
		var phase = "loading";
		var phaseAt = -1;
		var stoppedAt = -1;
		var frames = 0;
		ns.addEventListener(NetStatusEvent.NET_STATUS, function(e:NetStatusEvent) {
			var code:String = e.info.code;
			// Buffer.Full/Empty/Flush and Seek.Complete timing depends on the download and the
			// frame clock; they are not part of this golden.
			if (code.indexOf("NetStream.Buffer.") == 0 || code == "NetStream.Seek.Complete")
				return;
			H.log(name + " status " + code);
			if (code == "NetStream.Seek.Notify" || code == "NetStream.Seek.InvalidTime") {
				phase = "seeked";
				phaseAt = frames;
			}
			if (code == "NetStream.Play.Stop" && stoppedAt < 0) {
				snap(name + " at Play.Stop", ns);
				stoppedAt = frames;
			}
		});
		snap(name + " before play", ns);
		ns.play(H.BASE + path);
		ns.pause();
		snap(name + " after play+pause", ns);
		var tick = null;
		tick = function(_) {
			frames++;
			if (phase == "loading" && ns.bytesTotal > 0 && ns.bytesLoaded == ns.bytesTotal) {
				phase = "loaded";
				phaseAt = frames;
			}
			if (phase == "loaded" && frames - phaseAt >= 30) {
				phase = "seeking";
				snap(name + " loaded, paused at start, 30 frames later", ns);
				ns.seek(seekTo);
			}
			if (phase == "seeked" && frames - phaseAt >= 30) {
				phase = "playing";
				snap(name + " 30 frames after seek (paused)", ns);
				ns.resume();
			}
			if (stoppedAt >= 0 && frames - stoppedAt >= 5) {
				Lib.current.removeEventListener(Event.ENTER_FRAME, tick);
				snap(name + " 5 frames after stop", ns);
				ns.close();
				snap(name + " after close", ns);
				next();
			}
		};
		Lib.current.addEventListener(Event.ENTER_FRAME, tick);
	}
}
