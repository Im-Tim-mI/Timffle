import flash.Lib;
import flash.events.Event;
import flash.events.HTTPStatusEvent;
import flash.events.IOErrorEvent;
import flash.events.ProgressEvent;
import flash.net.URLRequest;
import flash.net.URLStream;
import flash.utils.ByteArray;

/** URLStream on a fast multi-MB download (opt-2026-12 S2): the event order
 * open, progress*, httpStatus, complete; bytesLoaded monotonic and equal to
 * bytesAvailable + bytes consumed at every progress; the whole body intact
 * whether it is read as it arrives or only at complete; two streams loading at
 * once; load() again from inside a progress handler drops every event and byte
 * of the first download. How many progress events fire, and how many per frame,
 * depends on the network and is logged on "~" lines only.
 * Server: /data/slow?n=<chunks>&size=<bytes>&delay=<s> (byte i == U.slowByte(i)). */
class S2UrlStream {
	static var B = H.BASE;

	/** Per-stream observer. `consume` > 0 reads up to that many bytes per progress. */
	static function watch(tag:String, s:URLStream, consume:Int, onEnd:String->Void) {
		var order:Array<String> = [];
		var consumed = 0, bad = 0, nProg = 0, partial = 0, nonMono = 0, acctBad = 0, total = -1.0, lastLoaded = -1.0;
		var inFrame = 0, maxPerFrame = 0, framesWithProgress = 0;
		function add(n:String) {
			if (n == "progress" && order.length > 0 && order[order.length - 1] == "progress")
				return;
			order.push(n);
		}
		function eat(max:Int) {
			var n = Std.int(Math.min(s.bytesAvailable, max));
			if (n == 0)
				return;
			var b = new ByteArray();
			s.readBytes(b, 0, n);
			for (i in 0...n)
				if (b[i] != U.slowByte(consumed + i))
					bad++;
			consumed += n;
		}
		var onFrame = function(e:Event) {
			if (inFrame > 0) {
				framesWithProgress++;
				if (inFrame > maxPerFrame)
					maxPerFrame = inFrame;
			}
			inFrame = 0;
		};
		Lib.current.addEventListener(Event.ENTER_FRAME, onFrame);
		s.addEventListener(Event.OPEN, function(e:Event) {
			add("open");
			H.log(tag + " open: connected=" + s.connected + " bytesAvailable=" + s.bytesAvailable);
		});
		s.addEventListener(HTTPStatusEvent.HTTP_STATUS, function(e:HTTPStatusEvent) add("httpStatus(" + e.status + ")"));
		s.addEventListener(ProgressEvent.PROGRESS, function(e:ProgressEvent) {
			U.guard(tag + " progress", function() {
				add("progress");
				nProg++;
				inFrame++;
				if (total < 0)
					total = e.bytesTotal;
				else if (total != e.bytesTotal)
					H.log(tag + " bytesTotal changed " + total + " -> " + e.bytesTotal);
				if (e.bytesLoaded < lastLoaded)
					nonMono++;
				lastLoaded = e.bytesLoaded;
				if (e.bytesLoaded < e.bytesTotal)
					partial++;
				if (e.bytesLoaded - consumed != s.bytesAvailable)
					acctBad++;
				if (consume > 0)
					eat(consume);
			})();
		});
		var end = function(kind:String) {
			add(kind);
			Lib.current.removeEventListener(Event.ENTER_FRAME, onFrame);
			U.guard(tag + " " + kind, function() {
				var availAtEnd = s.bytesAvailable;
				eat(1 << 30);
				H.log(tag + " " + kind + ": connected=" + s.connected + " bytesTotal=" + total + " lastLoaded=" + lastLoaded
					+ " lastLoaded==total=" + (lastLoaded == total) + " availableAtEnd==total-consumedBefore=" + (availAtEnd == total - (consumed - availAtEnd)));
				H.log(tag + " order=" + order.join(","));
				H.log(tag + " progressive=" + (partial > 0) + " nonMonotonic=" + nonMono + " accountingErrors=" + acctBad
					+ " consumed=" + consumed + " badBytes=" + bad);
				H.log("~ " + tag + " progressCount=" + nProg + " maxPerFrame=" + maxPerFrame + " framesWithProgress=" + framesWithProgress);
				onEnd(kind);
			})();
		};
		s.addEventListener(Event.COMPLETE, function(e:Event) end("complete"));
		s.addEventListener(IOErrorEvent.IO_ERROR, function(e:IOErrorEvent) {
			H.log(tag + " ioError text=" + e.text + " errorID=" + e.errorID);
			end("ioError");
		});
	}

	static function main() {
		H.init("s2urlstream", 90000);

		// 4 MB in 64 chunks, 5 ms apart: many chunks land between two frames.
		var fast = B + "/data/slow?n=64&size=65536&delay=0.005";

		U.step("4 MB read only at complete", function(next) {
			var s = new URLStream();
			watch("A", s, 0, function(kind) next());
			s.load(new URLRequest(fast));
		});

		U.step("4 MB read as it arrives (up to 50000 bytes per progress)", function(next) {
			var s = new URLStream();
			watch("B", s, 50000, function(kind) next());
			s.load(new URLRequest(fast));
		});

		U.step("two streams at once (4 MB and 1 MB)", function(next) {
			var s1 = new URLStream(), s2 = new URLStream();
			var ended = 0;
			var endOrder:Array<String> = [];
			var onEnd = function(tag:String) {
				endOrder.push(tag);
				if (++ended == 2) {
					H.log("both ended; smaller first=" + (endOrder[0] == "D"));
					next();
				}
			};
			watch("C", s1, 0, function(kind) onEnd("C"));
			watch("D", s2, 4096, function(kind) onEnd("D"));
			s1.load(new URLRequest(fast));
			s2.load(new URLRequest(B + "/data/slow?n=16&size=65536&delay=0.005"));
		});

		U.step("load() again inside the first progress (1 MB, 20 ms chunks -> 4 KB)", function(next) {
			var s = new URLStream();
			var reloaded = false;
			var order:Array<String> = [];
			var totals = "";
			function add(n:String) {
				if (n == "progress" && order.length > 0 && order[order.length - 1] == "progress")
					return;
				order.push(n);
			}
			s.addEventListener(Event.OPEN, function(e:Event) add("open"));
			s.addEventListener(HTTPStatusEvent.HTTP_STATUS, function(e:HTTPStatusEvent) add("httpStatus(" + e.status + ")"));
			s.addEventListener(ProgressEvent.PROGRESS, function(e:ProgressEvent) {
				add("progress");
				if (totals.indexOf("[" + e.bytesTotal + "]") < 0)
					totals += "[" + e.bytesTotal + "]";
				if (!reloaded) {
					reloaded = true;
					H.log("first progress of the 1 MB load: bytesAvailable>0=" + (s.bytesAvailable > 0) + " -> load() 4 KB");
					s.load(new URLRequest(B + "/data/slow?n=4&size=1024&delay=0.05"));
					H.log("right after load(): connected=" + s.connected + " bytesAvailable=" + s.bytesAvailable);
				}
			});
			s.addEventListener(Event.COMPLETE, function(e:Event) {
				add("complete");
				H.log("complete: bytesAvailable=" + s.bytesAvailable + " (4096 = only the second download's bytes)");
			});
			s.addEventListener(IOErrorEvent.IO_ERROR, function(e:IOErrorEvent) add("ioError"));
			s.load(new URLRequest(B + "/data/slow?n=16&size=65536&delay=0.02"));
			// Longer than the first download would have taken: any leaked event shows up in order/totals.
			U.after(2500, function() {
				H.log("order=" + order.join(",") + " bytesTotal values seen=" + totals + " bytesAvailable=" + s.bytesAvailable);
				next();
			});
		});

		U.run();
	}
}
