using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace Demo
{
    [TestClass]
    public class FooTest
    {
        [TestMethod]
        public void Lt()
        {
            Assert.IsTrue(Foo.Lt(1, 2));
            Assert.IsFalse(Foo.Lt(1, 1));
        }
    }
}
