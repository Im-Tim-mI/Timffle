import flash.geom.Matrix3D;
import flash.geom.Vector3D;

/** Timing probe (no golden): Matrix3D.pointAt on a sheared, scaled, rotated matrix, many times.
 * Logs the elapsed time and one result so a change can be checked for identical output. */
class M1PointAt {
	static function make(a:Array<Float>):Matrix3D {
		var v = new flash.Vector<Float>();
		for (x in a)
			v.push(x);
		return new Matrix3D(v);
	}

	static function main() {
		H.init("m1pointat");
		var base = make([2, 0.5, 0.1, 0, 0.3, 1.5, -0.2, 0, -0.4, 0.25, 3, 0, 10, 20, 30, 1]);
		var pos = new Vector3D(1, 2, 3);
		var at = new Vector3D(5, -1, 2);
		var up = new Vector3D(0.2, 1, 0.1);
		var n = 200000;
		var m = base.clone();
		var t0 = flash.Lib.getTimer();
		for (i in 0...n) {
			m.copyFrom(base);
			m.pointAt(pos, at, up);
		}
		var t1 = flash.Lib.getTimer();
		H.log("pointAt x" + n + " ms=" + (t1 - t0));
		H.log("result " + [for (i in 0...16) m.rawData[i]].join(","));
		H.done();
	}
}
