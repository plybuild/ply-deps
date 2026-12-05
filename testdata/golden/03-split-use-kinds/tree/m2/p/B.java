package p;
@Ann
class B extends Base {
 Gen<A> g;
 A[] arr;
 A.In in;
 int v = A.x;
 Runnable r = A::go;
 Object o = new A();
 Object c = (A) null;
 p.A fq;
 void f() { A.go(); }
}
