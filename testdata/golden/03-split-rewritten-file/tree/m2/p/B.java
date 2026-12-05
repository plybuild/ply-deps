package p;
class B {
 void f(Object o) {
  if (o instanceof p.Point(var A)) {}
  A.go();
 }
 void g() { A.go(); }
 B(int n) {
  int A = n;
  <String>this(A, A);
 }
 <T> B(int a, int b) {}
 void h() { A.go(); }
}
