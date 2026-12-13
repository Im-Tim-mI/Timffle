/** Timing probe (no golden): repeated `xml.item` child lookups on a node with many children. */
class M1Xml {
	static function main() {
		H.init("m1xml");
		var XMLC:Dynamic = untyped __global__["XML"];
		var parts = ["<table>"];
		for (i in 0...300)
			parts.push(i % 3 == 0 ? "<other id='" + i + "'/>" : "<item id='" + i + "'/>");
		parts.push("</table>");
		var x:Dynamic = Type.createInstance(XMLC, [parts.join("")]);
		var n = 50000;
		var total = 0;
		var t0 = flash.Lib.getTimer();
		for (i in 0...n) {
			var list:Dynamic = x.item;
			total += list.length();
		}
		var t1 = flash.Lib.getTimer();
		H.log("xml.item x" + n + " ms=" + (t1 - t0) + " total=" + total);
		H.done();
	}
}
