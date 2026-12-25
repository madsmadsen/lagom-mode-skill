using NUnit.Framework;

namespace Demo
{
    [TestFixture]
    public class FooTest
    {
        [Test]
        public void Lt()
        {
            Assert.IsTrue(Foo.Lt(1, 2));
            Assert.IsFalse(Foo.Lt(1, 1));
        }
    }
}
