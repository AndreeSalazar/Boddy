// Equivalente estable y sin unsafe de mem::DropGuard para liberar un Lease.
struct LeaseGuard<T, F: FnOnce(T)> {
    value: Option<T>,
    finish: Option<F>,
}
impl<T, F: FnOnce(T)> LeaseGuard<T, F> {
    fn new(value: T, finish: F) -> Self {
        Self { value: Some(value), finish: Some(finish) }
    }
}
impl<T, F: FnOnce(T)> std::ops::Deref for LeaseGuard<T, F> {
    type Target = T;
    fn deref(&self) -> &T { self.value.as_ref().expect("live lease") }
}
impl<T, F: FnOnce(T)> std::ops::DerefMut for LeaseGuard<T, F> {
    fn deref_mut(&mut self) -> &mut T { self.value.as_mut().expect("live lease") }
}
impl<T, F: FnOnce(T)> Drop for LeaseGuard<T, F> {
    fn drop(&mut self) {
        if let (Some(value), Some(finish)) = (self.value.take(), self.finish.take()) {
            finish(value);
        }
    }
}
