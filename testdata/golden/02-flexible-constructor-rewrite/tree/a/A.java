package a;
class A extends B {
 A(int x) {
  int y = x + 1;
  super(y);
 }
 A() {
  int z = 0;
  this(z);
 }
}
class B {
 B(int x) {}
}
